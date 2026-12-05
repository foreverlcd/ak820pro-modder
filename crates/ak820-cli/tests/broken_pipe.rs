//! Printing into a pipe whose reader is gone must end the CLI with SIGPIPE,
//! not a panic (which aborts and dumps core with panic = "abort").

#[cfg(unix)]
#[test]
fn closed_stdout_ends_with_sigpipe_not_abort() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Command, Stdio};

    // `lighting modes` needs no keyboard; the read end is closed before it prints.
    let mut child = Command::new(env!("CARGO_BIN_EXE_ak820"))
        .args(["lighting", "modes"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ak820");
    drop(child.stdout.take()); // close the read end before it prints
    let status = child.wait().expect("wait for ak820");
    assert_ne!(status.signal(), Some(libc::SIGABRT), "aborted: {status:?}");
    assert!(
        status.success() || status.signal() == Some(libc::SIGPIPE),
        "unexpected exit: {status:?}"
    );
}
