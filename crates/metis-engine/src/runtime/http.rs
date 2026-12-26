use super::*;

/// Scripts written into their own address that run in one look for requests. The rest wait for
/// the next one, so that the page still answers in time.
const LOCAL_SCRIPTS: usize = 8;
const LOCAL_SCRIPT_TIME: std::time::Duration = std::time::Duration::from_millis(250);

impl Session {
    pub fn take_script_http(&mut self) -> Result<Option<crate::protocol::ScriptHttpRequest>> {
        let started = std::time::Instant::now();
        let mut local = 0;
        let request = loop {
            if local == LOCAL_SCRIPTS || local > 0 && started.elapsed() > LOCAL_SCRIPT_TIME {
                return Ok(None);
            }
            let request = self.take_page_script_http()?;
            let Some(answer) = request.as_ref().and_then(|it| self.local_script(it)) else {
                break request;
            };
            local += 1;
            self.complete_script_http(&answer)?;
        };
        match request {
            Some(request) => {
                if let Some(script) = &request.script {
                    self.graph.shared.grants.borrow_mut().insert(
                        format!("metis-dynamic-script-{}", request.id),
                        modules::Grant {
                            nonce: script.nonce.clone(),
                            parser_inserted: false,
                        },
                    );
                }
                Ok(Some(request))
            }
            // Module loads wait behind everything the page itself asked for.
            None => {
                self.collect_module_scripts()?;
                self.graph.collect_imports();
                self.run_ready_waiting()?;
                self.graph.collect_imports();
                if self.graph.capped && !self.graph.told {
                    self.graph.told = true;
                    self.warnings.push(crate::protocol::TOO_MANY_MODULES.into());
                }
                Ok(self.graph.next_request())
            }
        }
    }
    /// The answer to a classic script whose address holds its source: nothing is asked of the
    /// network, and the page's policy and integrity decide as for any other script.
    fn local_script(
        &self,
        request: &crate::protocol::ScriptHttpRequest,
    ) -> Option<crate::protocol::ScriptHttpResult> {
        let script = request.script.as_ref()?;
        if script.module || !modules::is_data_address(&request.target) {
            return None;
        }
        let integrity = script.integrity.as_deref();
        let source = url::Url::parse(&request.target)
            .ok()
            .filter(|url| {
                let policy = self.graph.shared.policy.borrow();
                policy.as_ref().is_some_and(|policy| {
                    policy.added_script(url, script.nonce.as_deref(), integrity)
                })
            })
            .and_then(|_| modules::data_script(&request.target))
            .filter(|body| integrity.is_none_or(|hash| crate::csp::integrity_matches(hash, body)));
        Some(crate::protocol::ScriptHttpResult {
            id: request.id,
            status: if source.is_some() { 200 } else { 0 },
            url: "data:text/javascript,".into(),
            text: source.unwrap_or_default(),
            ..Default::default()
        })
    }
    fn collect_module_scripts(&mut self) -> Result<()> {
        let graph = &mut self.graph;
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let take: rquickjs::Function = bridge.get("takeModuleScript")?;
            while let Some(script) = take.call::<_, Option<String>>(())? {
                graph.add_script(serde_json::from_str(&script)?);
            }
            Ok(())
        })
    }
    pub(super) fn take_page_script_http(
        &self,
    ) -> Result<Option<crate::protocol::ScriptHttpRequest>> {
        self.reset_deadline();
        let mut heap_pressure = false;
        let submit = |heap_pressure: &mut bool| {
            self.context.with(|ctx| -> Result<_> {
                let bridge = self.bridge.clone().restore(&ctx)?;
                let take: rquickjs::Function = bridge.get("takeScriptHttp")?;
                let encoded: String = match take.call(()) {
                    Ok(encoded) => encoded,
                    Err(error) => {
                        *heap_pressure = Self::is_heap_pressure(&ctx, &error);
                        return Err(error.into());
                    }
                };
                let request: Option<crate::protocol::ScriptHttpRequest> =
                    serde_json::from_str(&encoded)?;
                if request.is_some() {
                    let acknowledge: rquickjs::Function = bridge.get("acknowledgeScriptHttp")?;
                    acknowledge.call::<_, ()>(())?;
                }
                Ok(request)
            })
        };
        let result = submit(&mut heap_pressure);
        if !heap_pressure || cpu_budget::overdue(&self.deadline) {
            return result;
        }
        self.heap_failure.set(true);
        self._runtime.run_gc();
        Self::ensure_budget(&self.deadline)?;
        // The bridge holds the selected request until the broker side accepts
        // its serialization, so retrying cannot silently skip that request.
        submit(&mut heap_pressure)
    }
    /// A module the broker delivered or refused: store it, then run every entry that was
    /// waiting for it, which may in turn miss the next import and wait again.
    pub(super) fn complete_module(
        &mut self,
        address: String,
        result: &crate::protocol::ScriptHttpResult,
    ) -> Result<()> {
        // An empty module has a valid, empty namespace. HTTP failures use a non-2xx status.
        if (200..=299).contains(&result.status) {
            self.graph.hint(&address, &result.text);
            self.graph
                .shared
                .sources
                .borrow_mut()
                .insert(address, result.text.clone());
        } else {
            self.graph.shared.failed.borrow_mut().insert(address);
        }
        self.run_ready_waiting()
    }
    /// Declare again every waiting entry whose missing import has arrived or been refused.
    pub(super) fn run_ready_waiting(&mut self) -> Result<()> {
        if !self.graph.runnable() {
            return Ok(());
        }
        // Declaring and running an application-sized module is the same work as its script chunk.
        cpu_budget::arm(&self.deadline, self.large_script_budget.max(self.budget));
        self.rearm_collection();
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.graph.waiting)
            .into_iter()
            .partition(|entry| self.graph.ready(&entry.needs));
        self.graph.waiting = rest;
        let deadline = self.deadline.clone();
        let shared = self.graph.shared.clone();
        for entry in ready {
            shared.missing.borrow_mut().clear();
            let graph = &mut self.graph;
            let warnings = &mut self.warnings;
            self.context.with(|ctx| -> Result<()> {
                let outcome = shared
                    .declare(&ctx, &entry.name, &entry.source)
                    .and_then(|module| module.eval())
                    .map(|_| ());
                if outcome.is_err() {
                    let error = ctx.catch();
                    if cpu_budget::overdue(&deadline) {
                        bail!("JavaScript execution deadline exceeded (module evaluation)");
                    }
                    let miss = shared.missing.borrow_mut().pop();
                    if let Some(needs) = miss {
                        graph.want(needs.clone());
                        graph.waiting.push(modules::Waiting { needs, ..entry });
                    } else {
                        let place = Self::failure_place(&error);
                        let detail = error
                            .as_exception()
                            .and_then(|e| e.message())
                            .or_else(|| error.as_string().and_then(|value| value.to_string().ok()))
                            .unwrap_or_else(|| "threw a value without an error message".into());
                        let detail: String = crate::engine::safe_text(&detail)
                            .replace(['\n', '\t'], " ")
                            .chars()
                            .take(180)
                            .collect();
                        if warnings.len() < 100 {
                            warnings.push(format!("Script {}: {detail}{place}", entry.label));
                        }
                    }
                }
                jobs::checkpoint(&ctx, &self.deadline)?;
                Ok(())
            })?;
            Self::ensure_budget(&self.deadline)?;
        }
        self.run_ready_imports()
    }
    /// Settle every `import()` whose module can now be linked, or never will be.
    pub(super) fn run_ready_imports(&mut self) -> Result<()> {
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.graph.imports)
            .into_iter()
            .partition(|entry| self.graph.ready(&entry.needs));
        self.graph.imports = rest;
        let shared = self.graph.shared.clone();
        for mut entry in ready {
            shared.missing.borrow_mut().clear();
            let graph = &mut self.graph;
            self.context.with(|ctx| -> Result<()> {
                let bridge = self.bridge.clone().restore(&ctx)?;
                let settle: rquickjs::Function = bridge.get("settleImport")?;
                let finish: rquickjs::Function = bridge.get("finishModuleScript")?;
                let known = shared.declared.borrow().contains(&entry.address);
                let linked = if known {
                    Ok(())
                } else {
                    shared.load(&ctx, &entry.address).map(|_| ())
                };
                let outcome = linked.and_then(|()| shared.resume_import(&ctx, &entry.address));
                Self::ensure_budget(&self.deadline).context("dynamic import")?;
                match outcome {
                    Ok(promise) if entry.element => {
                        let none = rquickjs::Undefined;
                        finish.call::<_, ()>((entry.id, promise, none))?;
                    }
                    Ok(promise) => settle.call::<_, ()>((entry.id, promise))?,
                    Err(error) => {
                        let value = if matches!(error, rquickjs::Error::Exception) {
                            ctx.catch()
                        } else {
                            rquickjs::Value::new_undefined(ctx.clone())
                        };
                        let miss = shared.missing.borrow_mut().pop();
                        if let Some(needs) = miss {
                            graph.want(needs.clone());
                            entry.needs = needs;
                            graph.imports.push(entry);
                        } else if entry.element {
                            finish.call::<_, ()>((entry.id, rquickjs::Null, value))?;
                        } else {
                            let fail: rquickjs::Function = bridge.get("failImport")?;
                            fail.call::<_, ()>((entry.id, entry.address.as_str(), value))?;
                        }
                    }
                }
                jobs::checkpoint(&ctx, &self.deadline)?;
                Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)
            })?;
            Self::ensure_budget(&self.deadline)?;
        }
        Ok(())
    }
    pub fn take_sockets(&self) -> Result<Vec<crate::protocol::SocketAction>> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let take: rquickjs::Function = bridge.get("takeSockets")?;
            let actions = take.call::<_, Option<String>>(());
            if actions.is_err() {
                ctx.catch();
            }
            Ok(actions?.map_or_else(|| Ok(Vec::new()), |text| serde_json::from_str(&text))?)
        })
    }
    pub fn complete_sockets(&mut self, events: &[crate::protocol::SocketEvent]) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.rearm_collection();
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let deliver: rquickjs::Function = bridge.get("socketEvents")?;
            let call = deliver.call::<_, ()>((serde_json::to_string(events)?,));
            Self::ensure_budget(&self.deadline)?;
            call?;
            jobs::checkpoint(&ctx, &self.deadline)?;
            Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)
        })
    }
    pub fn complete_script_http(
        &mut self,
        result: &crate::protocol::ScriptHttpResult,
    ) -> Result<()> {
        // A deadline error alone does not say which script ran out of time.
        self.complete_script_http_inner(result).map_err(|error| {
            let message = format!("{error:#}");
            if message.contains("deadline exceeded") {
                anyhow::anyhow!(
                    "{message} ({} byte script, request {})",
                    result.text.len(),
                    result.id
                )
            } else {
                error
            }
        })
    }
    pub(super) fn complete_script_http_inner(
        &mut self,
        result: &crate::protocol::ScriptHttpResult,
    ) -> Result<()> {
        result.validate_for_mode(self.mode)?;
        if let Some(address) = self.graph.finish(result.id) {
            return self.complete_module(address, result);
        }
        // XHR, fetch and media completions always run under the normal deadline.
        self.reset_deadline();
        self.rearm_collection();
        let mut heap_pressure = false;
        let completed = self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let start_script: rquickjs::Function = bridge.get("startDynamicScript")?;
            let start_style: rquickjs::Function = bridge.get("startStylesheet")?;
            let stylesheet: Option<String> = start_style.call((result.id,))?;
            let call = if let Some(href) = stylesheet {
                let loaded = (200..=299).contains(&result.status);
                if loaded {
                    self.loaded_styles.push((href, result.text.clone()));
                }
                let finish: rquickjs::Function = bridge.get("finishStylesheet")?;
                finish.call::<_, ()>((if loaded { "load" } else { "error" },))
            } else if start_script.call::<_, bool>((result.id,))? {
                // Only dynamic scripts run load/error handlers capable of bootstrapping
                // an application. Use actual page ticks, not the shared HTTP id sequence.
                if result.text.len() > LARGE_SCRIPT_BYTES || self.ticks_run < STARTUP_TICKS {
                    cpu_budget::arm(&self.deadline, self.large_script_budget.max(self.budget));
                }
                let loaded = (200..=299).contains(&result.status);
                if loaded {
                    let mut options = rquickjs::context::EvalOptions::default();
                    options.strict = false;
                    let filename = format!("metis-dynamic-script-{}", result.id);
                    self.graph
                        .shared
                        .script_bases
                        .borrow_mut()
                        .insert(filename.clone(), result.url.clone());
                    options.filename = Some(filename);
                    let evaluation =
                        ctx.eval_with_options::<(), _>(result.text.as_bytes().to_vec(), options);
                    if let Err(error) = evaluation {
                        if matches!(error, rquickjs::Error::Exception) {
                            let mut value = ctx.catch();
                            Self::ensure_budget(&self.deadline)?;
                            let emit: rquickjs::Function = bridge.get("emitScriptError")?;
                            let (detail, warning) = if result.muted_script_errors {
                                value = rquickjs::Value::new_null(ctx.clone());
                                ("Script error.".to_owned(), "Script error.".to_owned())
                            } else {
                                let detail = Self::failure_text(&Self::thrown(&value));
                                let place = Self::failure_place(&value);
                                let warning = format!("Added script: {detail}{place}");
                                (detail, warning)
                            };
                            if !emit.call::<_, bool>((value, detail))? {
                                self.warnings.push(warning);
                            }
                        } else {
                            return Err(error.into());
                        }
                    }
                    jobs::checkpoint(&ctx, &self.deadline)?;
                }
                let finish: rquickjs::Function = bridge.get("finishDynamicScript")?;
                finish.call::<_, ()>((if loaded { "load" } else { "error" },))
            } else {
                let complete: rquickjs::Function = bridge.get("completeScriptHttp")?;
                let (fields, bytes) = split_body(result)?;
                // Decoding here instead of in the page's own interpreter: a list of a few
                // hundred kilobytes took it longer than the rest of the update.
                let text = bytes.as_ref().map(|bytes| {
                    String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
                        .into_owned()
                });
                let bytes = bytes
                    .map(|bytes| rquickjs::ArrayBuffer::new(ctx.clone(), bytes))
                    .transpose()?;
                complete.call::<_, ()>((fields, bytes, text))
            };
            if let Err(error) = &call {
                heap_pressure = Self::is_heap_pressure(&ctx, error);
            }
            Self::ensure_budget(&self.deadline)?;
            call?;
            jobs::checkpoint(&ctx, &self.deadline)?;
            Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)
        });
        if completed.is_err() && heap_pressure {
            self.heap_failure.set(true);
            if !self.background_heap_recovered {
                return self.recover_heap();
            }
        }
        completed
    }
}

/// An answer without its body, and the body as bytes. Text answers keep theirs in the fields.
fn split_body(result: &crate::protocol::ScriptHttpResult) -> Result<(String, Option<Vec<u8>>)> {
    use base64::Engine as _;
    let Some(encoded) = &result.bytes_base64 else {
        return Ok((serde_json::to_string(result)?, None));
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded)?;
    let fields = crate::protocol::ScriptHttpResult {
        id: result.id,
        status: result.status,
        status_text: result.status_text.clone(),
        url: result.url.clone(),
        headers: result.headers.clone(),
        text: result.text.clone(),
        timed_out: result.timed_out,
        redirected: result.redirected,
        cors: result.cors,
        muted_script_errors: result.muted_script_errors,
        opaque: result.opaque,
        bytes_base64: None,
    };
    Ok((serde_json::to_string(&fields)?, Some(bytes)))
}
