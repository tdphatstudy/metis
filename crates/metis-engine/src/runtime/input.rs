use super::*;

impl Session {
    pub fn take_navigation(&self) -> Result<Option<crate::protocol::NavigationRequest>> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let take: rquickjs::Function = bridge.get("takeNavigation")?;
            let encoded: String = take.call(())?;
            let request: Option<crate::protocol::NavigationRequest> =
                serde_json::from_str(&encoded)?;
            if let Some(request) = &request {
                request.validate()?;
            }
            Ok(request)
        })
    }
    pub fn refresh_local(
        &self,
        local: &std::collections::BTreeMap<String, String>,
        source: Option<&str>,
        cleared: bool,
        databases: &str,
    ) -> Result<()> {
        let encoded = serde_json::to_string(local)?;
        self.reset_deadline();
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let refresh: rquickjs::Function = bridge.get("refreshLocal")?;
            Ok(refresh.call((ctx.json_parse(encoded)?, source, cleared, databases))?)
        })
    }
    pub fn set_cookies(&self, cookies: &str) -> Result<()> {
        self.reset_deadline();
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let set: rquickjs::Function = bridge.get("setCookies")?;
            Ok(set.call((cookies,))?)
        })
    }
    /// What scripts changed in `localStorage` and `sessionStorage` since the last call.
    pub fn take_storage(&self) -> Result<crate::protocol::StorageChanges> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let take: rquickjs::Function = bridge.get("takeStorage")?;
            let changes = take.call::<_, Option<String>>(());
            if changes.is_err() {
                ctx.catch();
            }
            Ok(changes?.map_or_else(
                || Ok(Default::default()),
                |text| serde_json::from_str(&text),
            )?)
        })
    }
    pub fn commit_location(&mut self, parts: &crate::protocol::LocationParts) -> Result<()> {
        self.commit_navigation(parts, crate::protocol::NavigationKind::Assign)
    }
    pub fn commit_navigation(
        &mut self,
        parts: &crate::protocol::LocationParts,
        kind: crate::protocol::NavigationKind,
    ) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        parts.validate()?;
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let commit: rquickjs::Function = bridge.get("commitLocation")?;
            commit.call::<_, ()>((serde_json::to_string(parts)?, serde_json::to_string(&kind)?))?;
            jobs::checkpoint(&ctx, &self.deadline)?;
            Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)
        })
    }
    /// Tells the page that files it waits for are here, by node, with their size in pixels;
    /// no size means that the picture cannot be shown.
    pub fn pictures_arrived(&mut self, list: &[(usize, u32, u32)]) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let arrived: rquickjs::Function = bridge.get("pictureArrived")?;
            for picture in list {
                let result = arrived.call::<_, ()>(*picture);
                if result.is_err() {
                    ctx.catch();
                }
                Self::ensure_budget(&self.deadline)?;
                result?;
                jobs::checkpoint(&ctx, &self.deadline)?;
            }
            Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)
        })
    }
    /// Tells the page where its elements are. Nothing runs yet: observers hear of it on the
    /// next turn.
    pub fn placed(&mut self, places: &[crate::engine::ElementBox]) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        let mut sorted = places.to_vec();
        sorted.truncate(crate::engine::MAX_NODES);
        // An element is where its first box is.
        sorted.sort_by_key(|place| place.node);
        sorted.dedup_by_key(|place| place.node);
        let list: Vec<u32> = sorted
            .iter()
            .flat_map(|p| [p.node, p.x, p.y, p.width, p.height])
            .collect();
        if list == self.places {
            return Ok(());
        }
        self.reset_deadline();
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let placed: rquickjs::Function = bridge.get("placed")?;
            let given = rquickjs::TypedArray::<u32>::new(ctx.clone(), list.clone())?;
            if placed.call::<_, ()>((given,)).is_err() {
                ctx.catch();
            }
            Self::ensure_budget(&self.deadline)
        })?;
        self.places = list;
        Ok(())
    }
    /// The reader moved to this row of the page.
    pub fn scrolled(&mut self, row: usize) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let scrolled: rquickjs::Function = bridge.get("scrolled")?;
            let moved = scrolled.call::<_, bool>((row.min(crate::engine::MAX_LINES),));
            if moved.is_err() {
                ctx.catch();
            }
            Self::ensure_budget(&self.deadline)?;
            if moved.unwrap_or(false) {
                jobs::checkpoint(&ctx, &self.deadline)?;
                Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)?;
            }
            Ok(())
        })
    }
    /// Whether a script of the page listens for scrolling.
    pub fn follows_scroll(&self) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.context.with(|ctx| {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let follows: rquickjs::Function = bridge.get("followsScroll")?;
            Ok(follows.call(())?)
        })
    }
    pub fn set_field(&mut self, field: &crate::protocol::FieldUpdate) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let set: rquickjs::Function = bridge.get("setField")?;
            Ok(set.call((field.target, field.value.as_str(), field.checked))?)
        })
    }
    pub fn event(&mut self, target: usize, kind: &str, value: Option<&str>) -> Result<bool> {
        self.dispatch_input("event", target, kind, value)
    }

    pub fn edit_control(&mut self, target: usize, kind: &str, value: &str) -> Result<bool> {
        self.dispatch_input("editControl", target, kind, Some(value))
    }

    fn dispatch_input(
        &mut self,
        method: &str,
        target: usize,
        kind: &str,
        value: Option<&str>,
    ) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.rearm_collection();
        self.context.with(|ctx| -> Result<bool> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            if kind == "click" {
                // As a pointer does it: many menus open when it goes down.
                let press: rquickjs::Function = bridge.get("press")?;
                for step in ["pointerdown", "mousedown", "pointerup", "mouseup"] {
                    let pressed = press.call::<_, ()>((target, step));
                    if pressed.is_err() {
                        ctx.catch();
                    }
                    Self::ensure_budget(&self.deadline)?;
                    pressed?;
                    // What the step set off is done before the next one arrives.
                    Self::drain_background_jobs(&ctx, self.deadline.get(), &mut 100)?;
                    Self::ensure_budget(&self.deadline)?;
                }
            }
            let event: rquickjs::Function = bridge.get(method)?;
            let result = event.call::<_, rquickjs::Value>((target, kind, value));
            if result.is_err() {
                ctx.catch();
            }
            Self::ensure_budget(&self.deadline)?;
            let result = result?;
            let mut remaining = 100;
            let mut checkpoint = || {
                let drained =
                    Self::drain_background_jobs(&ctx, self.deadline.get(), &mut remaining);
                Self::ensure_budget(&self.deadline)?;
                drained
            };
            let drained = checkpoint()?;
            let prevented = if let Some(enter) = result.as_function() {
                // Let batched views observe the edited value before Enter.
                // Use the current clock, one timer turn and the same hard
                // deadline and microtask budget for the entire edit.
                if drained {
                    bridge
                        .get::<_, rquickjs::Function>("startTimerTurn")?
                        .call::<_, ()>(())?;
                    let run: rquickjs::Function = bridge.get("runDueTimer")?;
                    for _ in 0..8 {
                        if !run.call::<_, bool>(())? || !checkpoint()? {
                            break;
                        }
                    }
                }
                Self::ensure_budget(&self.deadline)?;
                let prevented = enter.call::<_, bool>(())?;
                checkpoint()?;
                prevented
            } else {
                result.as_bool().context("Invalid input result")?
            };
            Self::ensure_budget(&self.deadline)?;
            Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)?;
            Ok(prevented)
        })
    }
    /// The node the document currently has focused, if any.
    pub fn focused(&self) -> Result<Option<usize>> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let focused: rquickjs::Function = bridge.get("focused")?;
            Ok(focused.call(())?)
        })
    }
    pub fn set_viewport(&mut self, columns: usize) -> Result<()> {
        self.resize(columns, None)
    }
    pub fn resize(&mut self, columns: usize, rows: Option<usize>) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let update: rquickjs::Function = bridge.get("viewport")?;
            let result =
                update.call::<_, bool>((columns.clamp(10, 240), rows.map(|n| n.clamp(1, 240))));
            if result.is_err() {
                ctx.catch();
            }
            Self::ensure_budget(&self.deadline)?;
            if result? {
                jobs::checkpoint(&ctx, &self.deadline)?;
                Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)?;
            }
            Ok(())
        })
    }
}
