#[cfg(target_os = "linux")]
struct Watcher;

#[cfg(target_os = "linux")]
#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: String) {
        println!("registered {service}");
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
}

#[cfg(target_os = "linux")]
fn main() -> zbus::Result<()> {
    zbus::block_on(async {
        let _conn = zbus::connection::Builder::session()?
            .name("org.kde.StatusNotifierWatcher")?
            .serve_at("/StatusNotifierWatcher", Watcher)?
            .build()
            .await?;
        println!("watcher ready");
        std::future::pending().await
    })
}

#[cfg(not(target_os = "linux"))]
fn main() {}
