use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use pi_tools::FileMutationQueue;
use tokio::sync::oneshot;

fn temp_workspace(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("pi-tools-{name}-{nanos}"));
    std::fs::create_dir_all(&path).expect("temp workspace should be created");
    path
}

#[tokio::test]
async fn same_file_mutations_are_serialized_without_lost_content() {
    let cwd = temp_workspace("queue");
    let file = cwd.join("file.txt");
    std::fs::write(&file, "").expect("initial file should be written");

    let queue = Arc::new(FileMutationQueue::default());
    let first_started_queue = Arc::clone(&queue);
    let second_queue = Arc::clone(&queue);
    let first_file = file.clone();
    let second_file = file.clone();
    let (first_started_tx, first_started_rx) = oneshot::channel();
    let (allow_first_finish_tx, allow_first_finish_rx) = oneshot::channel();

    let first = tokio::spawn(async move {
        first_started_queue
            .mutate(first_file, move |path| async move {
                first_started_tx
                    .send(())
                    .expect("test should observe first mutation start");
                allow_first_finish_rx
                    .await
                    .expect("test should allow first mutation to finish");
                let current = std::fs::read_to_string(&path)?;
                std::fs::write(&path, format!("{current}first\n"))
            })
            .await
    });

    first_started_rx
        .await
        .expect("first mutation should start before second is queued");

    let second = tokio::spawn(async move {
        second_queue
            .mutate(second_file, move |path| async move {
                let current = std::fs::read_to_string(&path)?;
                std::fs::write(&path, format!("{current}second\n"))
            })
            .await
    });

    allow_first_finish_tx
        .send(())
        .expect("first mutation should still be waiting");

    first
        .await
        .expect("first task should join")
        .expect("first mutation should succeed");
    second
        .await
        .expect("second task should join")
        .expect("second mutation should succeed");

    let content = std::fs::read_to_string(file).expect("file should be readable");
    assert_eq!("first\nsecond\n", content);
}

#[tokio::test]
async fn path_aliases_share_a_queue_lock_and_idle_locks_are_removed() {
    let cwd = temp_workspace("queue-alias");
    let file = cwd.join("file.txt");
    let link = cwd.join("link.txt");
    std::fs::write(&file, "").expect("initial file should be written");

    #[cfg(unix)]
    std::os::unix::fs::symlink(&file, &link).expect("file symlink should be created");

    #[cfg(windows)]
    std::os::windows::fs::symlink_file(&file, &link).expect("file symlink should be created");

    let queue = Arc::new(FileMutationQueue::default());
    let first_queue = Arc::clone(&queue);
    let second_queue = Arc::clone(&queue);
    let (first_started_tx, first_started_rx) = oneshot::channel();
    let (allow_first_finish_tx, allow_first_finish_rx) = oneshot::channel();
    let (second_started_tx, mut second_started_rx) = oneshot::channel();

    let first = tokio::spawn(async move {
        first_queue
            .mutate(file, move |path| async move {
                first_started_tx
                    .send(())
                    .expect("test should observe first mutation start");
                allow_first_finish_rx
                    .await
                    .expect("test should allow first mutation to finish");
                std::fs::write(path, "first\n")
            })
            .await
    });

    first_started_rx
        .await
        .expect("first mutation should start before second is queued");

    let second = tokio::spawn(async move {
        second_queue
            .mutate(link, move |path| async move {
                second_started_tx
                    .send(())
                    .expect("test should observe second mutation start");
                let current = std::fs::read_to_string(&path)?;
                std::fs::write(path, format!("{current}second\n"))
            })
            .await
    });

    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(50), &mut second_started_rx)
            .await
            .is_err(),
        "alias mutation should wait for the existing file lock"
    );

    allow_first_finish_tx
        .send(())
        .expect("first mutation should still be waiting");
    second_started_rx
        .await
        .expect("second mutation should start after first mutation finishes");

    first
        .await
        .expect("first task should join")
        .expect("first mutation should succeed");
    second
        .await
        .expect("second task should join")
        .expect("second mutation should succeed");

    assert_eq!(
        0,
        queue.tracked_paths_len().await,
        "idle queue locks should be removed"
    );
}
