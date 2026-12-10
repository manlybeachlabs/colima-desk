//! The fake command-line tools of the live backend. Each tool is a module here and a thin binary in `src/bin/`; they share no state but
//! the world files (`World::file`) and the private folders the environment names. They never touch a real Docker, Colima, Kubernetes or `~/.ssh`.

pub mod colima;
pub mod dockerd;
pub mod kubectl;
pub mod ssh;
