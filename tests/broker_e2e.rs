use gradle_queue::broker::protocol::{BrokerRequest, JobState, SubmitRequest, SubmitResponse, WaitResult};
use gradle_queue::{broker, client};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_repo(tag: &str, sleep_pings: u32, exit_code: i32) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("gq-e2e-{}-{}-{tag}", std::process::id(), nanos));
    fs::create_dir_all(&dir).unwrap();
    let bat = dir.join("gradlew.bat");
    fs::write(
        &bat,
        format!(
            "@echo off\r\necho ^> Task :app:assembleDebug\r\nping -n {sleep_pings} 127.0.0.1 >nul\r\necho BUILD DONE {tag}\r\nexit /b {exit_code}\r\n"
        ),
    )
    .unwrap();
    dir
}

#[tokio::test]
async fn e2e_single_project_coalesce_and_cross_project_parallel_and_async_wait() {
    let pipe = format!(
        r"\\.\pipe\WindowsGradleQueue.test.{}.{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    std::env::set_var("WINDOWS_GRADLE_QUEUE_PIPE", &pipe);

    let broker_handle = tokio::spawn(async {
        let _ = broker::run_broker().await;
    });

    // Wait briefly for broker pipe to come up.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    let repo_a = temp_repo("repoA", 3, 0);
    let repo_b = temp_repo("repoB", 3, 0);

    // 1. Submit 1st build on RepoA (starts immediately on Lane 0).
    let sub_a1: SubmitResponse = client::call(&BrokerRequest::Submit(SubmitRequest {
        project_dir: repo_a.display().to_string(),
        gradle_argv: vec!["assembleDebug".into()],
        java_home: r"C:\Windows".into(),
        weight: None,
        attach_if_running: false,
    }))
    .await
    .unwrap();
    assert!(!sub_a1.coalesced);

    // 2. Submit 3 duplicate builds on RepoA while sub_a1 is running -> must coalesce into 1 trailing queued job!
    let sub_a2: SubmitResponse = client::call(&BrokerRequest::Submit(SubmitRequest {
        project_dir: repo_a.display().to_string(),
        gradle_argv: vec!["assembleDebug".into()],
        java_home: r"C:\Windows".into(),
        weight: None,
        attach_if_running: false,
    }))
    .await
    .unwrap();
    assert!(!sub_a2.coalesced);

    let sub_a3: SubmitResponse = client::call(&BrokerRequest::Submit(SubmitRequest {
        project_dir: repo_a.display().to_string(),
        gradle_argv: vec!["assembleDebug".into()],
        java_home: r"C:\Windows".into(),
        weight: None,
        attach_if_running: false,
    }))
    .await
    .unwrap();
    assert!(sub_a3.coalesced);
    assert_eq!(sub_a3.job.id, sub_a2.job.id);

    // 3. Submit build on RepoB -> must run in parallel on Lane 1!
    let sub_b: SubmitResponse = client::call(&BrokerRequest::Submit(SubmitRequest {
        project_dir: repo_b.display().to_string(),
        gradle_argv: vec!["assembleDebug".into()],
        java_home: r"C:\Windows".into(),
        weight: None,
        attach_if_running: false,
    }))
    .await
    .unwrap();

    // 4. Async short wait (1s) on sub_a2 should return finished=false without cancelling it!
    let short_wait: WaitResult = client::wait_streaming(
        &sub_a2.job.id,
        1,
        0,
        false,
        |_, _| {},
        |_, _, _| {},
    )
    .await
    .unwrap();
    assert!(!short_wait.finished);

    // 5. Full wait on all jobs -> all succeed cleanly.
    let res_a1 = client::wait_streaming(&sub_a1.job.id, 30, 0, false, |_, _| {}, |_, _, _| {})
        .await
        .unwrap();
    let res_b = client::wait_streaming(&sub_b.job.id, 30, 0, false, |_, _| {}, |_, _, _| {})
        .await
        .unwrap();
    let res_a2 = client::wait_streaming(&sub_a2.job.id, 30, 0, false, |_, _| {}, |_, _, _| {})
        .await
        .unwrap();

    assert_eq!(res_a1.job.state, JobState::Succeeded);
    assert_eq!(res_b.job.state, JobState::Succeeded);
    assert_eq!(res_a2.job.state, JobState::Succeeded);
    assert_eq!(res_a2.job.coalesced_count, 2);

    let _: serde_json::Value = client::call(&BrokerRequest::Shutdown).await.unwrap();
    let _ = broker_handle.await;

    let _ = fs::remove_dir_all(&repo_a);
    let _ = fs::remove_dir_all(&repo_b);
}
