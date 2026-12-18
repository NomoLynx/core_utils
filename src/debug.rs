use crate::ansi::Color;

use crate::log::init_logger;

pub static mut SHOW_DEBUG: bool = true;

#[track_caller]
pub fn debug_string(data: String) {
    if crate::diagnostics::capture_message(crate::diagnostics::Severity::Debug, &data, std::panic::Location::caller()) {
        return;
    }
    unsafe {
        if SHOW_DEBUG {
            let _ = init_logger();
            let location = std::panic::Location::caller();
            let file = location.file();
            let line = location.line();
            let s = format!("Debug ({file}:{line}:0): {data}");
            log::debug!("{}", s);
            eprintln!("{}", Color::Blue.paint(s))
        }
    }
}

pub fn debug_str(data: &str) {
    debug_string(data.to_string())
}

#[track_caller]
pub fn warn_string(data: String) {
    if crate::diagnostics::capture_message(crate::diagnostics::Severity::Warning, &data, std::panic::Location::caller()) {
        return;
    }
    let _= init_logger();
    let location = std::panic::Location::caller();
    let file = location.file();
    let line = location.line();
    let s = format!("Warning ({file}:{line}:0): {data}");
    log::warn!("{}", s);
    eprintln!("{}", Color::Yellow.paint(s))
}

pub fn output_str(data: &str) {
    output_string(data.to_string())
}

#[track_caller]
pub fn output_string(data: String) {
    if crate::diagnostics::capture_message(crate::diagnostics::Severity::Info, &data, std::panic::Location::caller()) {
        return;
    }
    let s = format!("Info: {}", data);
    println!("{}", Color::Green.paint(s))
}

#[track_caller]
pub fn error_string(data: String) {
    if crate::diagnostics::capture_message(crate::diagnostics::Severity::Error, &data, std::panic::Location::caller()) {
        return;
    }
    let _ = init_logger();
    let location = std::panic::Location::caller();
    let file = location.file();
    let line = location.line();
    let s = format!("Error ({file}:{line}:0): {}", data);
    log::error!("{}", s);
    eprintln!("{}", Color::Red.paint(s))
}

pub fn error_str(data: &str) {
    error_string(data.to_string())
}

#[track_caller]
pub fn progress_string(data: String) {
    if crate::diagnostics::capture_message(crate::diagnostics::Severity::Info, &format!("Doing {data}"), std::panic::Location::caller()) {
        return;
    }
    let s = format!("Doing {data}");
    println!("{}", Color::Cyan.paint(s))
}

#[macro_export]
macro_rules! debug_string_var {
    ($($var:ident),*) => {
        $(
            debug_string(format!("var name = **{}**", stringify!($var)));
            debug_string(format!("{} = {:?}\\r\\n", stringify!($var), $var));
        )*
    };
}
