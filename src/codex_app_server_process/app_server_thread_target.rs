/// Select whether a controlled turn starts a persisted thread or resumes one.
#[derive(Debug)]
pub enum AppServerThreadTarget {
    Start { cwd: String },
    Resume { thread_id: String },
}
