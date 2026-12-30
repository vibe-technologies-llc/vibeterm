use std::{env, fs};

const THREADS: &str = "/proc/self/task";

pub fn leave_out_a_layer_by((name, value): (&str, &str)) {
    let is_alone = fs::read_dir(THREADS).is_ok_and(|threads| threads.count() == 1);

    if is_alone && env::var_os(name).is_none() {
        unsafe { env::set_var(name, value) };
    }
}
