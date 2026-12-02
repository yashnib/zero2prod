mod dashboard;

pub use dashboard::admin_dashboard;

mod password;
mod logout;

mod newsletters;

pub use password::*;
pub use logout::log_out;
pub use newsletters::*;