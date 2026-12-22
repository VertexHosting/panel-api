use axum::http::StatusCode;

pub const OK: &str = "(๑>◡<๑)";

pub const CREATED: &str = "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧";

pub const ACCEPTED: &str = "(｡•̀ᴗ-)✧";

pub const NO_CONTENT: &str = "(￣ー￣)";

pub const BAD_REQUEST: &str = "(・・?)";

pub const UNAUTHORIZED: &str = "(￢_￢)";

pub const FORBIDDEN: &str = "(＃`Д´)";

pub const NOT_FOUND: &str = "(・_・ヾ)";

pub const METHOD_NOT_ALLOWED: &str = "(¬_¬)";

pub const CONFLICT: &str = "(ง •̀_•́)ง";

pub const PAYLOAD_TOO_LARGE: &str = "(ノ_<。)";

pub const UNPROCESSABLE_ENTITY: &str = "(；⌣̀_⌣́)";

pub const TOO_MANY_REQUESTS: &str = "(＠_＠;)";

pub const INTERNAL_SERVER_ERROR: &str = "(╥﹏╥)";

pub const BAD_GATEWAY: &str = "(⊙_⊙;)";

pub const SERVICE_UNAVAILABLE: &str = "(－_－) zzZ";

pub const GATEWAY_TIMEOUT: &str = "(；￣Д￣)";

pub(super) fn for_status(status: StatusCode) -> &'static str {
    match status {
        StatusCode::OK => OK,
        StatusCode::CREATED => CREATED,
        StatusCode::ACCEPTED => ACCEPTED,
        StatusCode::NO_CONTENT => NO_CONTENT,
        StatusCode::BAD_REQUEST => BAD_REQUEST,
        StatusCode::UNAUTHORIZED => UNAUTHORIZED,
        StatusCode::FORBIDDEN => FORBIDDEN,
        StatusCode::NOT_FOUND => NOT_FOUND,
        StatusCode::METHOD_NOT_ALLOWED => METHOD_NOT_ALLOWED,
        StatusCode::CONFLICT => CONFLICT,
        StatusCode::PAYLOAD_TOO_LARGE => PAYLOAD_TOO_LARGE,
        StatusCode::UNPROCESSABLE_ENTITY => UNPROCESSABLE_ENTITY,
        StatusCode::TOO_MANY_REQUESTS => TOO_MANY_REQUESTS,
        StatusCode::INTERNAL_SERVER_ERROR => INTERNAL_SERVER_ERROR,
        StatusCode::BAD_GATEWAY => BAD_GATEWAY,
        StatusCode::SERVICE_UNAVAILABLE => SERVICE_UNAVAILABLE,
        StatusCode::GATEWAY_TIMEOUT => GATEWAY_TIMEOUT,
        _ => INTERNAL_SERVER_ERROR,
    }
}
