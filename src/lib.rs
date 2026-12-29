pub mod bits;
pub mod debug;
pub mod diagnostics;
pub mod escaped_string;
pub mod filesystem;
pub mod number;
pub mod range;
pub mod string;
pub mod expr_value;
pub mod unique_id;
pub mod vec;
pub mod core_utils_error;
pub mod file_object;
pub mod tree;
pub mod log;
pub mod history_var;
pub mod egraph;
pub mod indexed_store;
pub mod datetime;
pub mod random;
pub mod ansi;
pub mod copy_to_output;
pub mod source_location;
pub mod hex;

pub mod traits {
    pub mod generate_code;
}

pub use expr_value::{CLRObjectComputeResult, ExprValue};