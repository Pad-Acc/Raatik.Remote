//! History of a multiplexed port forward: a record covers one tunnel, so it ends when the
//! tunnel ends, even while the listener stays open.

use super::*;
use crate::raatik::{test_support::ran_in_own_process, HistoryInterval, HistoryQuery};
use crate::raatik::{HistoryRecord, HistoryStore, OwnerIdentity};
use hbb_common::{bytes::Bytes, config::Config, tcp::FramedStream, tokio::net::TcpListener};
use std::{path::PathBuf, time::Duration};

#[derive(Clone)]
struct TestUi {
    id: String,
    lc: Arc<RwLock<LoginConfigHandler>>,
}

impl TestUi {
    fn new(id: &str) -> Self {
        let mut lc = LoginConfigHandler::default();
        lc.port_forward_mux = true;
        Self {
            id: id.to_owned(),
            lc: Arc::new(RwLock::new(lc)),
        }
    }
}

#[async_trait::async_trait]
impl Interface for TestUi {
    fn send(&self, _data: Data) {}
    fn msgbox(&self, _msgtype: &str, _title: &str, _text: &str, _link: &str) {}
    fn handle_login_error(&self, _err: &str) -> bool {
        false
    }
    fn handle_peer_info(&self, _pi: PeerInfo) {}
    fn set_multiple_windows_session(&self, _sessions: Vec<WindowsSession>) {}
    async fn handle_hash(
        &self,
        _pass: &str,
        _hash: Hash,
        _trust: &mut crate::trusted_devices::client::Session,
        _peer: &mut Stream,
    ) -> bool {
        false
    }
    async fn handle_login_from_ui(
        &self,
        _os_username: String,
        _os_password: String,
        _password: String,
        _remember: bool,
        _trust: &mut crate::trusted_devices::client::Session,
        _peer: &mut Stream,
    ) {
    }
    async fn handle_test_delay(&self, _t: TestDelay, _peer: &mut Stream) {}
    fn get_lch(&self) -> Arc<RwLock<LoginConfigHandler>> {
        self.lc.clone()
    }
    fn get_id(&self) -> String {
        self.id.clone()
    }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// Accepts one connection as the peer and logs it in, with or without the shared tunnel.
async fn peer_logs_in(peer: &TcpListener, mux: bool) -> FramedStream {
    let (socket, addr) = peer.accept().await.unwrap();
    let mut stream = FramedStream::from(socket, addr);
    let mut pi = PeerInfo::new();
    pi.hostname = "peer-host".to_owned();
    pi.features = Some(Features {
        port_forward_mux: mux,
        ..Default::default()
    })
    .into();
    let mut response = LoginResponse::new();
    response.set_peer_info(pi);
    let mut msg = Message::new();
    msg.set_login_response(response);
    stream
        .send_bytes(Bytes::from(msg.write_to_bytes().unwrap()))
        .await
        .unwrap();
    stream
}

/// Waits until `done` accepts the stored records, oldest first.
async fn wait_for_records(
    store: &HistoryStore,
    what: &str,
    done: impl Fn(&[HistoryRecord]) -> bool,
) -> Vec<HistoryRecord> {
    let query = HistoryQuery {
        search: String::new(),
        from_utc_ms: None,
        to_utc_ms: None,
        offset: 0,
        limit: 10,
    };
    let mut records = Vec::new();
    for _ in 0..100 {
        records = store.query(&query).unwrap().records;
        records.sort_by_key(|r| r.started_at_utc_ms);
        if done(&records) {
            return records;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: {records:?}");
}

struct RemoveDir(PathBuf);

impl Drop for RemoveDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn tunnel_end_finishes_the_record_while_the_listener_lives() {
    // The listener writes to the history folder of the app name, so use another name.
    if ran_in_own_process(concat!(
        module_path!(),
        "::tunnel_end_finishes_the_record_while_the_listener_lives"
    )) {
        return;
    }
    let app = format!("RaatikHistoryTest{}", uuid::Uuid::new_v4());
    *hbb_common::config::APP_NAME.write().unwrap() = app.clone();
    let root = Config::path("history/v1");
    let app_dir = root.ancestors().find(|p| p.ends_with(&app)).unwrap();
    let _remove = RemoveDir(app_dir.to_owned());
    let store = HistoryStore::open(root).unwrap();

    rt().block_on(async {
        let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let id = peer.local_addr().unwrap().to_string();
        let port = {
            let free = TcpListener::bind("127.0.0.1:0").await.unwrap();
            free.local_addr().unwrap().port()
        };
        let ui = TestUi::new(&id);
        let (ui_sender, ui_receiver) = mpsc::unbounded_channel();
        let listener = tokio::spawn(listen(
            id,
            String::new(),
            port as i32,
            ui.clone(),
            ui_receiver,
            "",
            "",
            ui.get_lch(),
            "localhost".to_owned(),
            80,
        ));
        let connect = || async move {
            for _ in 0..100 {
                if let Ok(app) = TcpStream::connect(("127.0.0.1", port)).await {
                    return app;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            panic!("the listener did not start");
        };

        let _first_app = connect().await;
        let tunnel = peer_logs_in(&peer, true).await;
        wait_for_records(&store, "no record for the tunnel", |r| {
            r.len() == 1 && r[0].status == "active"
        })
        .await;

        // The peer goes away; the window, and so the listener, stays open.
        drop(tunnel);
        // While Windows replaces the file, a query may find no record for a moment.
        wait_for_records(&store, "the record outlived its tunnel", |r| {
            r.len() == 1 && r[0].status == "completed"
        })
        .await;
        assert!(!listener.is_finished());

        // The next login lands on a peer without the shared tunnel.
        let _second_app = connect().await;
        let _legacy = peer_logs_in(&peer, false).await;
        let records = wait_for_records(&store, "no record for the legacy login", |r| {
            r.len() == 2 && r[1].status == "active"
        })
        .await;
        assert!(records[0].ended_at_utc_ms.unwrap() <= records[1].started_at_utc_ms);

        ui_sender.send(Data::Close).ok();
        listener.await.unwrap().unwrap();
        wait_for_records(&store, "the listener left a record open", |r| {
            r.len() == 2 && r.iter().all(|r| r.status == "completed")
        })
        .await;
    });
}

#[test]
fn a_new_login_finishes_the_previous_record_even_if_it_fails() {
    let root = std::env::temp_dir().join(format!("raatik-forward-{}", uuid::Uuid::new_v4()));
    let _remove = RemoveDir(root.clone());
    let store = Arc::new(HistoryStore::open(root).unwrap());
    let previous = HistoryInterval::start(
        store.clone(),
        "123456".to_owned(),
        String::new(),
        "port_forward".to_owned(),
        OwnerIdentity {
            pid: std::process::id(),
            started_at: 1,
        },
    )
    .unwrap();
    let record_id = previous.record_id().to_owned();

    rt().block_on(async {
        // A peer that hangs up at once, so the login fails.
        let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let id = peer.local_addr().unwrap().to_string();
        let hang_up = tokio::spawn(async move { drop(peer.accept().await) });
        let local = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let _app = TcpStream::connect(local.local_addr().unwrap())
            .await
            .unwrap();
        let (forward, addr) = local.accept().await.unwrap();

        let tunnel = Tunnel::new();
        tunnel.claim();
        let mut history = Some(ForwardHistory::new(Some(previous), "fwd:test".to_owned()));
        let (_ui_sender, mut ui_receiver) = mpsc::unbounded_channel();
        let stop = establish_tunnel(
            &tunnel,
            &mut history,
            &mut Vec::new(),
            &id,
            "",
            &mut ui_receiver,
            &TestUi::new(&id),
            forward,
            addr,
            "",
            "",
            false,
            "localhost",
            80,
        )
        .await;
        hang_up.await.unwrap();
        assert!(!stop);
        assert_eq!(store.get(&record_id).unwrap().status, "completed");
        assert!(history.is_none());
    });
}
