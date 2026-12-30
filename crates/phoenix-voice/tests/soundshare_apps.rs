#![cfg(all(target_os = "linux", feature = "audio"))]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use phoenix_voice::connection::AudioOut;
use phoenix_voice::media::AudioDecoder;
use phoenix_voice::media::opus::OpusDecoder;
use phoenix_voice::media::soundshare::{Soundshare, Source};
use tokio::sync::mpsc::UnboundedReceiver;

const ROLE: &str = "PHX_SOUNDSHARE_ROLE";
const LIVE: &str = "PHX_SOUNDSHARE_LIVE";
const TEST: &str = "only_the_sound_of_other_applications_is_shared";
const BLOCK: usize = 4800;

fn pactl(args: &[&str]) -> String {
    let out = Command::new("pactl").env("LC_ALL", "C.UTF-8").args(args).output().expect("pactl");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn kill(pid: u32) {
    let _ = Command::new("kill").args(["-9", &pid.to_string()]).stderr(Stdio::null()).status();
}

fn tone(dir: &Path, hz: u32) -> PathBuf {
    let path = dir.join(format!("{hz}.raw"));
    let second: Vec<u8> = (0..48_000u32)
        .flat_map(|i| {
            let s = ((i as f32 * hz as f32 * std::f32::consts::TAU / 48_000.).sin() * 6000.) as i16;
            [s, s].into_iter().flat_map(i16::to_le_bytes)
        })
        .collect();
    let mut file = std::fs::File::create(&path).expect("tone file");
    for _ in 0..90 {
        file.write_all(&second).expect("tone file");
    }
    path
}

fn move_to(app: &App, sink: &str) {
    let inputs: serde_json::Value = serde_json::from_str(&pactl(&["-f", "json", "list", "sink-inputs"])).expect("sink inputs");
    let pid = app.0.to_string();
    let index = inputs.as_array().into_iter().flatten().find(|i| i.pointer("/properties/application.process.id").and_then(serde_json::Value::as_str) == Some(pid.as_str())).and_then(|i| i["index"].as_u64()).expect("sink input");
    pactl(&["move-sink-input", &index.to_string(), sink]);
}

struct App(u32);

impl App {
    fn start(dir: &Path, hz: u32, extra: &[&str]) -> Self {
        let out = Command::new("sh")
            .env("LC_ALL", "C.UTF-8")
            .args(["-c", "pacat --raw --format=s16le --rate=48000 --channels=2 --latency-msec=50 \"$@\" >/dev/null 2>&1 </dev/null & echo $!", "sh"])
            .args(extra)
            .arg(tone(dir, hz))
            .output()
            .expect("pacat");
        Self(String::from_utf8_lossy(&out.stdout).trim().parse().expect("pid"))
    }
}

impl Drop for App {
    fn drop(&mut self) {
        kill(self.0);
    }
}

fn magnitude(block: &[f32], hz: f32) -> f32 {
    let k = 2. * (std::f32::consts::TAU * hz / 48_000.).cos();
    let (a, b) = block.iter().fold((0f32, 0f32), |(a, b), s| (s + k * a - b, a));
    (a * a + b * b - k * a * b).max(0.).sqrt() * 2. / block.len() as f32
}

struct Ear {
    rx: UnboundedReceiver<AudioOut>,
    decoder: OpusDecoder,
}

struct Heard(Vec<f32>);

impl Heard {
    fn blocks(&self, hz: f32) -> impl Iterator<Item = f32> {
        self.0.as_chunks::<BLOCK>().0.iter().map(move |b| magnitude(b, hz))
    }

    fn assert(&self, step: &str, present: &[f32], absent: &[f32]) {
        for &hz in present {
            let n = self.blocks(hz).count().max(1);
            let mean = self.blocks(hz).sum::<f32>() / n as f32;
            eprintln!("{step}: {hz} Hz mean {mean:.0}");
            assert!(mean > 2500., "{step}: {hz} Hz should be shared, mean {mean:.0}");
        }
        for &hz in absent {
            let max = self.blocks(hz).fold(0f32, f32::max);
            eprintln!("{step}: {hz} Hz max {max:.0}");
            assert!(max < 400., "{step}: {hz} Hz should not be shared, max {max:.0}");
        }
    }
}

impl Ear {
    fn listen(&mut self, time: Duration) -> Heard {
        while let Ok(message) = self.rx.try_recv() {
            if let AudioOut::Frame(f) = message {
                self.decoder.decode(Some(&f)).expect("opus");
            }
        }
        let end = Instant::now() + time;
        let mut left = Vec::new();
        while Instant::now() < end {
            match self.rx.try_recv() {
                Ok(AudioOut::Frame(f)) => left.extend(self.decoder.decode(Some(&f)).expect("opus").as_chunks::<2>().0.iter().map(|s| f32::from(s[0]))),
                Ok(AudioOut::End) => left.extend(std::iter::repeat_n(0., 960)),
                Err(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        Heard(left)
    }
}

fn settle(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn phoenix(dir: &Path) {
    let second = Duration::from_secs(1);
    let mut own = Command::new("pacat")
        .args(["--raw", "--format=s16le", "--rate=48000", "--channels=2", "--latency-msec=50"])
        .arg(tone(dir, 1000))
        .stdout(Stdio::null())
        .spawn()
        .expect("pacat");
    let mic = App::start(dir, 2000, &["-d", "bouche"]);
    let first = App::start(dir, 400, &["-d", "hp"]);
    let elsewhere = App::start(dir, 800, &["-d", "autre"]);
    settle(1000);

    let open = || ["source-outputs", "clients"].map(|kind| pactl(&["list", "short", kind]).lines().count());
    let baseline = open();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let share = Soundshare::start(Source::Monitor, tx).expect("stream sound");
    let mut ear = Ear { rx, decoder: OpusDecoder::new(true).expect("opus") };
    settle(1500);
    ear.listen(second).assert("start", &[400.], &[1000., 2000., 800.]);

    let later = App::start(dir, 600, &["--property=media.name=Éléphant à l'écran"]);
    settle(1700);
    ear.listen(second).assert("started later", &[400., 600.], &[1000., 2000.]);
    drop(later);
    ear.listen(second).assert("being stopped", &[400.], &[1000., 2000.]);
    ear.listen(second).assert("stopped", &[400.], &[600., 1000., 2000.]);
    let again = App::start(dir, 600, &[]);
    settle(1700);
    ear.listen(second).assert("relaunched", &[400., 600.], &[1000., 2000.]);
    drop(again);

    drop(share);
    settle(600);
    assert_eq!(open(), baseline, "a capture or its connection outlived the stream sound");
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let share = Soundshare::start(Source::Monitor, tx).expect("stream sound");
    let mut ear = Ear { rx, decoder: OpusDecoder::new(true).expect("opus") };
    settle(1500);

    pactl(&["set-default-sink", "autre"]);
    move_to(&first, "hp");
    settle(2000);
    ear.listen(second).assert("default output changed", &[800.], &[400., 1000., 2000.]);
    pactl(&["set-default-sink", "hp"]);
    move_to(&first, "hp");
    move_to(&elsewhere, "autre");
    settle(2000);
    ear.listen(second).assert("default output back", &[400.], &[800., 1000., 2000.]);

    drop(first);
    ear.listen(second).assert("last one being stopped", &[], &[1000., 2000.]);
    ear.listen(second).assert("nothing left", &[], &[400., 1000., 2000.]);

    let _last = App::start(dir, 400, &["-d", "hp"]);
    settle(1500);
    ear.listen(second).assert("capture open before the kill", &[400.], &[1000., 2000.]);
    println!("READY {} {} {} {}", own.id(), mic.0, elsewhere.0, _last.0);
    settle(30_000);
    drop(share);
    let _ = own.kill();
    let _ = own.wait();
}

struct Server {
    child: Option<Child>,
    dir: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn server_env(dir: &Path) -> Vec<(&'static str, String)> {
    let at = |p: &str| dir.join(p).display().to_string();
    vec![("HOME", at("")), ("XDG_RUNTIME_DIR", at("")), ("PULSE_SERVER", format!("unix:{}", at("native")))]
}

fn private_server(dir: &Path) -> Child {
    let env = server_env(dir);
    let socket = format!("module-native-protocol-unix socket={} auth-anonymous=1", dir.join("native").display());
    let child = Command::new("pulseaudio")
        .envs(env.iter().map(|(k, v)| (*k, v)))
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .args(["-n", "--daemonize=no", "--exit-idle-time=-1", "--use-pid-file=no", "--disable-shm=yes", "--log-level=error"])
        .args(["-L", &socket])
        .args(["-L", "module-null-sink sink_name=hp", "-L", "module-null-sink sink_name=autre", "-L", "module-null-sink sink_name=bouche"])
        .spawn()
        .expect("pulseaudio");
    let ready = Instant::now() + Duration::from_secs(5);
    let client = |args: &[&str]| Command::new("pactl").envs(env.iter().map(|(k, v)| (*k, v))).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    while !client(&["info"]) {
        assert!(Instant::now() < ready, "the private pulseaudio did not start");
        settle(50);
    }
    assert!(client(&["set-default-sink", "hp"]));
    assert!(client(&["set-default-source", "bouche.monitor"]));
    child
}

#[test]
fn only_the_sound_of_other_applications_is_shared() {
    let dir = std::env::var_os(ROLE).map(PathBuf::from);
    if let Some(dir) = dir {
        return phoenix(&dir);
    }
    let live = std::env::var_os(LIVE).is_some();
    if !live && !Command::new("pulseaudio").arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no pulseaudio binary");
        return;
    }
    let dir = std::env::temp_dir().join(format!("phx-sound-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut server = Server { child: None, dir: dir.clone() };
    if !live {
        server.child = Some(private_server(&dir));
    }
    let env = if live { Vec::new() } else { server_env(&dir) };
    let list = |kind: &str| {
        let out = Command::new("pactl").envs(env.iter().map(|(k, v)| (*k, v))).args(["list", "short", kind]).output().expect("pactl");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let (outputs, modules) = (list("source-outputs"), list("modules"));

    let mut command = Command::new(std::env::current_exe().expect("test binary"));
    command.args([TEST, "--exact", "--nocapture", "--test-threads=1"]).env(ROLE, &dir).envs(env.iter().map(|(k, v)| (*k, v))).stdout(Stdio::piped());
    if !live {
        command.env("LC_ALL", "C").env_remove("XDG_CONFIG_HOME").env_remove("DBUS_SESSION_BUS_ADDRESS");
    }
    let mut child = command.spawn().expect("phoenix process");
    let ready = BufReader::new(child.stdout.take().expect("stdout")).lines().map_while(Result::ok).find_map(|l| l.split_once("READY ").map(|(_, pids)| pids.to_owned()));
    let during = list("source-outputs");
    let _ = child.kill();
    let _ = child.wait();
    let pids: Vec<u32> = ready.as_deref().unwrap_or_default().split_whitespace().filter_map(|p| p.parse().ok()).collect();
    settle(1000);
    let (left_outputs, left_modules) = (list("source-outputs"), list("modules"));
    pids.into_iter().for_each(kill);
    assert!(ready.is_some(), "the phoenix process failed");
    assert!(during.lines().count() > outputs.lines().count(), "no capture was open before the kill");
    assert_eq!(left_outputs.lines().count(), outputs.lines().count(), "a capture outlived Phoenix: {left_outputs}");
    assert_eq!(left_modules, modules);
}
