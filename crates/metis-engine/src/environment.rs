//! Public browser identity shared by HTTP and the isolated scripting context.
use serde::Serialize;

pub const USER_AGENT: &str = concat!("Metis/", env!("CARGO_PKG_VERSION"));
// Use the same plausible default in HTTP and Navigator, without exposing host
// locale/environment variables. Profile-selectable language preferences are future work.
pub const ACCEPT_LANGUAGE: &str = "en-US";

#[derive(Serialize)]
pub struct NavigatorInfo {
    user_agent: &'static str,
    platform: String,
    languages: [&'static str; 1],
}

pub fn navigator() -> NavigatorInfo {
    NavigatorInfo {
        user_agent: USER_AGENT,
        platform: format!("Linux {}", std::env::consts::ARCH),
        languages: [ACCEPT_LANGUAGE],
    }
}
