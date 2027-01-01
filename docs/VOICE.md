# Voice: how audio flows

`crates/phoenix-voice` holds the transport, `crates/phoenix-app/src/voice` drives it from the UI.

## Sending

microphone (cpal / PulseAudio) → `audio::device::encode_loop` (input volume, `audio::processing::InputChain`, gate or push-to-talk) → Opus 48 kHz mono 64 kb/s with in-band FEC → `DaveSession::encrypt` → RTP → `TransportCipher` (`*_rtpsize`) → UDP. op 5 SPEAKING is sent when transmission starts and 5 silence frames close it.

## Input processing (`audio::processing`)

Every 20 ms Opus frame goes through `InputChain` as two 10 ms blocks of 480 samples at 48 kHz mono, in this order:

1. high-pass filter + echo cancellation + "Standard" noise suppression: one `sonora::AudioProcessing` (pure Rust port of the WebRTC audio processing module, AEC3, NS level High, internal rate 48 kHz). Built only when echo cancellation or a noise suppressor is on.
2. RNNoise suppression: `nnnoiseless` (pure Rust RNNoise). Its voice probability feeds the Advanced Voice Activity gate.
3. Automatic gain control: a second `sonora::AudioProcessing` with only AGC2 (adaptive digital, default WebRTC parameters, limiter), so it runs after RNNoise like the client's chain runs AGC last.

The echo reference is the mixer output: `mix_loop` pushes each 20 ms frame it actually queues to the speakers into a `RenderTap` (bounded channel, mono downmix), with the queue length ahead of it in ms; the encode thread drains it before each capture block (`process_render_f32`) and sets the stream delay to that queue length + 10 ms. AEC3 also estimates the delay itself. Soundboard sounds and notification sounds (separate streams in `effects.rs`) are not part of the reference.

Latency added (cross-correlation in the self-test): Off 0 ms, Standard 6.9 ms (WebRTC NS overlap + band split), RNNoise 10.9 ms (overlap-add of one block), echo cancellation adds about 4 ms on top (14.9 ms for AEC3 + RNNoise + AGC2, the Voice Isolation chain).

Measured on 79a47024 (`PHX_AUDIOPROC_SELFTEST=1 int-bin/real_shots`, dev build with dependencies at opt-level 2, synthetic voice at −19 dBFS in pink + white noise at −33 dBFS):

| mode | noise reduction | SNR gain | latency | CPU per 10 ms block |
|---|---|---|---|---|
| off | 0.0 dB | 0.0 dB | 0 ms | 0 µs |
| Standard (WebRTC NS) | 17.2 dB | 16.0 dB | 6.9 ms | 28 µs (0.3 % of a core) |
| RNNoise | 24.8 dB | 24.1 dB | 10.9 ms | 114 µs (1.1 %) |
| AEC3 + RNNoise + AGC2 | 23.5 dB | 23.0 dB | 14.9 ms | 177 µs (1.8 %) |
| AEC3 + NS + AGC2 | 16.1 dB | 19.3 dB | 10.9 ms | 97 µs (1.0 %) |

Echo (60 ms delay, two reflections): echo −28.5 dBFS in, −64.3 dBFS out (35.7 dB removed), near-end talker during double talk −25.8 → −27.0 dBFS. Live in 〢🔊・phoenix-vocal (Voice Isolation, synthetic noisy voice, mixer reference running at 100 blocks/s): about 5 % of one core in the dev build, gate open on ~80 % of frames.

The chain is rebuilt only when a stage is switched on or off. `ChainSettings::from_control` reads the effective flags sent by the app; the synthetic tone input (`SYNTHETIC_INPUT`) bypasses the chain so the transport tests keep a steady tone, the synthetic noisy voice (`SYNTHETIC_VOICE_INPUT`) goes through it.

### Settings, profiles and the client model

Same fields and same override table as the client (`web.b63d846b329d6470.js`, defaults `e5`, profile table `e8`, merge `t3`):

| | stored default | Voice Isolation | Studio | Custom |
|---|---|---|---|---|
| echo cancellation | on | on | off | stored |
| noise suppression (Standard) | off | off | off | stored |
| noise cancellation (RNNoise) | on | on | off | stored |
| automatic gain control | on | on | off | stored |
| sensitivity | auto | auto | manual −84 dB | stored |
| Advanced Voice Activity (`vadUseKrisp`) | on | on | off | stored |
| input mode | stored | stored | voice activity | stored |

`VoicePrefs::processing()` applies the table and `controls()` sends the result. Each preset overrides the effective processing while Custom keeps its saved values. Custom offers an echo cancellation switch and a noise suppression selector with Krisp (RNNoise), Standard (WebRTC) and None. Automatic Gain Control and Advanced Voice Activity are in the advanced section. Advanced Voice Activity requires voice activity mode with automatic sensitivity. In old `voice.json` files, `noise_suppression` without `noise_cancellation` maps to RNNoise.

The waveform button opens noise suppression controls while connected. In Custom, switching the advanced filter on selects RNNoise and switching it off selects Standard. The settings selector also offers None. Voice Isolation locks the switch on, and Studio locks it off. The mic test plays the processed microphone locally and pauses call audio in both directions for the duration of the test. Closing the panel also stops its test.

With RNNoise, automatic sensitivity and `vad_use_krisp` enabled, the gate opens at a voice probability of 0.8, or 0.5 with AGC off, and stays open for 12 frames (240 ms). Other configurations use the level gate (`dsp::NoiseGate`).

The interface uses the Krisp label and wordmark for the corresponding mode. Phoenix runs the local RNNoise model from Xiph in that mode. It reduces steady background sounds such as fans and hum. Brief sounds such as keyboard clicks can still be audible. Discord uses the proprietary Krisp model. [Krisp wordmark source](https://krisp.ai/wp-content/themes/krisp-v4/imgs/img_logo_main.svg)

### Measuring

`cargo test -p phoenix-voice --features audio --lib processing` runs the generated-signal tests (synthetic voice: glottal pulses through three formant resonators, syllables and pauses; pink + white noise; echo path with a 60 ms delay and two reflections plus double talk). `PHX_AUDIOPROC_SELFTEST=1 int-bin/real_shots` prints one line per mode with the noise reduction, the SNR gain, the latency and the CPU time per 10 ms block, then exits. During a call, `PHOENIX_SOUND_LOG=1` prints every 5 s `voice-proc: chain=… in_db=… out_db=… open=… cpu_avg_us=… load=…% latency_ms=… render_blocks=… erle=…`.

Live test with a generated source: `PHX_VOICE=1 PHX_VOICE_TALK=1 PHX_VOICE_SOURCE=voice PHX_VOICE_PROFILE=iso PHX_CHANNEL=1574900893613039696 PHX_VOICE_HOLD=30000 PHOENIX_SOUND_LOG=1 int-bin/real_shots …` joins the test channel unmuted with the synthetic noisy voice (never the microphone), the profile is applied without saving `voice.json`.

## Receiving

UDP → `udp::classify_and_decrypt` → `rtp::parse_packet` → `connection::Receiver`:

1. the SSRC is mapped to a user from op 5 SPEAKING or op 12 VIDEO; packets of an unknown SSRC wait (25 per SSRC) until it is named;
2. `DaveSession::decrypt` removes the end-to-end layer with that sender's key ratchet (passthrough while DAVE is off, or 10 s after a transition);
3. the first non-silence frame raises `VoiceEvent::Speaking`, 300 ms without audio clears it;
4. the Opus frame goes to `audio::mixer::Mixer`: per-user jitter buffer, Opus decoder, FEC for a single loss, PLC for short bursts, `user volume × output volume`, deafen;
5. `audio::device::mix_loop` keeps ~60 ms queued on the output device chosen in the settings.

Go Live audio from a watched stream uses the same mixer, keyed `owner | STREAM_AUDIO_BIT`.

## Receiving video (cameras and Go Live)

UDP → transport decrypt → `video_rx::VideoReceiver` → `connection::open_video_frame` (DAVE) → `VoiceEvent::Video { codec, keyframe }` → `media::ffmpeg::FfmpegDecoder` (one ffmpeg per sender) → BGRA frame → `call_view::remote_image` / `stream_image` / PiP.

1. op 12 VIDEO gives each sender's layers (`streams[]`: `ssrc`, `rtx_ssrc`, `quality`, `active`; falls back to `video_ssrc`/`rtx_ssrc` when `streams` is empty). RTX packets (payload type + 1, 2-byte original sequence first) are put back in place.
2. Packets are ordered by extended sequence number; a frame is the run of packets that ends with the marker bit, all with the same timestamp. A gap sends a generic NACK (RTCP 205/1) at once and every 100 ms; after 400 ms the frame is dropped, the receiver skips to the next frame and asks for a keyframe. Delta frames are held back until a keyframe; while waiting, a PLI (RTCP 206/1) goes out every 200 ms. These are libwebrtc's receive defaults (NACK on gap, RTT 100 ms by default, keyframe request repeat 200 ms); the client's native media engine is not visible in JS.
3. Depacketizers: H.264 (single NAL, STAP-A, FU-A → Annex B), VP8 (descriptor stripped), AV1 (aggregation header → OBUs with size fields). DAVE is removed on the whole frame; for AV1 the sender encrypted the frame with the last OBU unsized, so a second try drops that size field.
4. Simulcast: frames of another layer of the same sender are only shown from a keyframe on, so a layer switch never shows a broken picture.
5. Decoding: ffmpeg reads IVF from stdin (`H264`, `VP80`, `AV01` fourccs; AV1 gets a temporal delimiter and size fields), writes PAM `rgba` frames that are turned into BGRA. Output keeps the sender's ratio, scaled down to fit 1280x720 (camera) or 1920x1080 (stream). Hardware decoding is asked with `-hwaccel`: `videotoolbox` on macOS, `d3d11va` on Windows, `auto` on Linux (VAAPI, VDPAU or CUDA, software if none works); `PHOENIX_VIDEO_HWACCEL=none` turns it off, another value is passed to ffmpeg as is. If a hardware decoder dies, the next ones are software. The codecs offered in Select Protocol are the decoders `ffmpeg -decoders` lists (H.264, VP8, AV1).
6. op 15 MEDIA_SINK_WANTS like the client (`MediaSinkWantsManager` and `GoLiveQualityManager` in `web.b63d846b329d6470.js`): see `sink_wants.rs` and `docs/parity/call-view.md`.

Go Live: « Regarder le stream » sends op 20 STREAM_WATCH only; STREAM_CREATE and STREAM_SERVER_UPDATE start a second voice connection on the stream's RTC server; its video and audio use the same path, audio as the mixer track `owner | STREAM_AUDIO_BIT`.

Testing video live: someone joins `〢🔊・phoenix-vocal` with their camera on (or streams a test window), Phoenix joins with `PHOENIX_SOUND_LOG=1 PHOENIX_VOICE_TRACE=1`. stderr prints `voice-trace: op 12 user=… layers=[…]`, `voice-trace: op 15 media sink wants …` and once per second `voice-net: … video_packets=… rtx=… frames=… shown=… dropped=… nacks=… plis=… video_decrypt_errors=…`. `shown` must grow at the sender's frame rate and `video_decrypt_errors` stay at 0.

## Sending video (camera and Go Live)

Capture (test pattern, v4l2, PipeWire portal) → `FfmpegH264` (libx264, Annex B with AUD) → `H264Packetizer::prepare_access_unit` (AUD dropped, SPS/PPS repeated before each IDR, 4-byte start codes) → `DaveSession::encrypt` → `packetize_prepared` (single NAL, STAP-A, FU-A, 1100-byte payloads) → RTP payload type 105 on the `video` SSRC from op 2 READY → transport encryption.

Fixed after the first real call with friends (user log of 8fc6cda5, 27/11):
1. Receiving: the server's op 12 has no `type` in `streams[]` (the client handler does not read a top-level `rtx_ssrc` either). Our decoder required them, so the whole op 12 was dropped (`ignoring undecodable voice gateway frame error=json: missing field type`), the streamer never got a layer, no op 15 asked for its video, and `video_packets` stayed at 0. Every op 12 field now has a default, as in the client's `tr()` (missing type means VIDEO).
2. Sending: DAVE left only the 1-byte NAL header of each H.264 slice in the clear. libdave (`codec_utils.cpp`, `BytesCoveringH264PPS`) keeps the NAL header and the slice header bytes up to the end of `pic_parameter_set_id` (three exp-Golomb values, emulation prevention bytes skipped) in the clear, because WebRTC's H.264 depacketizer reads the PPS id; with it encrypted, viewers dropped every frame and kept asking for keyframes. Only NAL types 1 and 5 are treated as slices, like libdave. The start-code check now covers the DAVE footer too (`ValidateEncryptedFrame` validates ciphertext and supplemental bytes).
3. PLI / FIR for the video SSRC force a new keyframe (`Camera::keyframe_flag`, at most once a second); before, a viewer that joined mid-stream waited for the next periodic keyframe (every 4 s) and a lost keyframe was never answered. NACKs are answered with RTX on the `rtx_ssrc` (payload type 106, original sequence first, original marker and timestamp), from the last 1024 packets.
4. op 12 `streams[].type` follows op 2 READY (the stream server answers `video` for a Go Live connection, the client copies READY's type into its stream parameters).

Stats on the stream connection (`voice-trace: stream(own) Stats(…)`): `video_packets_sent`, `video_keyframes_sent`, `video_keyframe_requests_received`, `video_nacks_received`, `video_rtx_sent`. A working stream shows `video_keyframe_requests_received` that stops growing once viewers have a picture.

Automated tests: `video_rx::tests` (order, NACK, RTX, loss, simulcast, H.264/AV1 frames), `connection::go_live_loop_tests` (generated H.264 → packetizer → DAVE → transport encryption → receiver with a lost packet recovered by NACK/RTX and a PLI → DAVE → ffmpeg), `tests/main/gateway_mock.rs` (Go Live op 2 / op 12 against a mock voice gateway), `sink_wants::tests` (ladder, focus, 1:1 size, Go Live), `media::ffmpeg::tests` (generated H.264 / VP8 / AV1 frames sent through RTP, the receiver and ffmpeg; ratio kept), `rtp::rtcp::tests` (NACK, FIR), `rtp::av1::tests`.

### Stream sound on Linux

Phoenix never records the whole output monitor: it opens one record stream per application (`direct_on_input_index` on the monitor of the default output, the `parec --monitor-stream` mechanism) and mixes them. Every 250 ms it reads the sink inputs and keeps those on the default output, leaving out its own process and its descendants, streams without a process id and loopbacks or filters (`node.link-group`). Audio is sent only once `pactl` shows the record stream bound to that application: the monitor as source on PulseAudio, no source and `target.object` on pipewire-pulse. `node.dont-reconnect` matters on PipeWire: without it, WirePlumber relinks the record stream to the default microphone when the application stops. Each record stream has its own connection, because two on one connection arrived in bursts on PipeWire. A server that refuses the per-application stream gives no sound and one warning. A session with forbidden capture devices captures nothing.

Limits: a new sound starts up to about half a second late, sounds without a process id (some system sounds) are not shared, programs started by Phoenix are treated as Phoenix, and an application routed to another output than the default one (for example through EasyEffects) is not shared.

`cargo test -p phoenix-voice --features audio --test soundshare_apps` runs on a private PulseAudio server. `PHX_SOUNDSHARE_LIVE=1` runs it on the current server instead, which needs null sinks `hp` (default), `autre` and `bouche`: it changes the default output, so only use it in a throwaway machine. Proven on 30/12/2026 with PulseAudio 16.1 and with PipeWire 0.3.65 / WirePlumber 0.4.13 in a virtual machine.

## Joining, switching and reconnecting

`voice::call::VoiceManager` keeps one target (guild, channel). Own VOICE_STATE_UPDATEs are matched against it (`own_voice_state`): the null state the gateway sends for the old guild when you join a channel of another guild, and the late leave of a quick leave-then-join, are ignored (they used to reset the target, so every later join of the session waited forever for a VOICE_SERVER_UPDATE it then dropped). The connection starts once the target has a session id (own voice state) and a server (VOICE_SERVER_UPDATE with an endpoint); a new endpoint or token restarts it, a null endpoint stops it until the next one.

Own voice states are also matched against the main gateway session id (`own_session`, the `session_id` of READY), like the client's RTC connection store (`VOICE_STATE_UPDATES` handler in `web.1732a939a32a5e17.js`: `t.sessionId===r ? … : t.guildId===i.guildId && … w()`). A state of another client of the same account (the official client, a phone) never lends its session id to the connection: before, a state of the official client in the joined or current channel replaced the session id, and the next identify or reconnect failed with 4006 (`Session is no longer valid`), which is not retried. When another client takes a voice channel in the guild of the current call, the call ends (`Idle`), as in the client; a leave (`channel_id` null) of another client, and any state of another client in another guild, are ignored. If either session id is unknown, the state counts as ours.

The decisions are pure functions over the manager state (`begin_join`, `on_voice_state`, `on_server_update`, `on_dropped`) and the tests replay the event orders of a switch: inside a guild (both orders of the two events), across guilds with the late leave and a stale VOICE_SERVER_UPDATE of the old guild, A→B→A inside a guild and across guilds, a switch while a reconnect is pending, and states of another session. The trace prints `guild=… ours=… action=…` for each own voice state and `server update target=… step=…` for each VOICE_SERVER_UPDATE, so a dropped event shows as `step=Nothing`.

The voice gateway gives up a connection attempt that has not received OP_HELLO 20 s after it started (`HELLO_TIMEOUT`, same as the client's voice socket: `e9=20*…SECOND`, « did not receive OP_HELLO in time »), including a WebSocket handshake that never completes. The error has no close code, so the manager retries it (1, 2, 4 s) instead of staying on « Connexion SCTR » forever.

Voice gateway: close codes other than 1000, 4003-4006, 4009, 4011, 4012, 4014, 4016, 4021, 4022 are resumed (op 7 with `seq_ack`, up to 5 tries). When the connection still fails and the error is transient (`connection::retryable`: no close code, 4009, 4015, socket or IP discovery failure), the manager identifies again with the same session and server after 1, 2 then 4 s, with a new DAVE session. 4014 (moved, channel deleted, server change) waits for the next VOICE_SERVER_UPDATE. An ICMP port unreachable on the media socket is ignored. Every 5 s an RTCP receiver report (one block per heard audio SSRC) keeps the UDP path open while the mic is muted.

DAVE: op 11 adds recognized users, op 13 removes the user and its decryptor; op 27 proposals are committed by every member (op 28), the server announces one commit (op 29) or sends the newcomer a welcome (op 30), each answers op 23. The other members' keys of the new epoch are installed as soon as the commit or welcome is processed, and only our own sender key waits for op 22, as libdave does (`PrepareDaveProtocolRatchets` updates every decryptor at prepare time, the encryptor at execute). Before (02/12), the decryptors also waited for op 22, so every frame a member sent with the new key between our welcome and our op 22 failed with `no key for sender` (logs of 30/11: up to 32 frames per join). The previous key of each sender is kept 10 s so frames sent during the transition still open (`dave::session::tests::a_third_member_joins_then_one_leaves`, `receiver_keys_are_ready_before_execute`).

A connection that has no op 4 SESSION_DESCRIPTION 20 s after it started (`connection::CONNECT_TIMEOUT`, same budget as OP_HELLO) ends with a retryable timeout, so the manager identifies again. The log of a guild switch on 30/11 13:56 shows the case it covers: hello, then no READY or session description and no error, the call stayed on « Connexion » until the user clicked again.

## Volumes

Sliders hold the value the client shows (perceptual, 0–200). The engine gets `voice::prefs::amplitude(value)`, the inverse of the client's module 792251: `n<1 ? n^2.8 : 10^((n-1)·6/20)` with `n = value/100`.

## Testing reception live

1. Someone else joins `〢🔊・phoenix-vocal` on Aperture Sciences and speaks (or plays music).
2. Start Phoenix on the account with `PHOENIX_SOUND_LOG=1` (add `PHOENIX_VOICE_TRACE=1` for gateway events), join the same channel, mic muted.
3. You should hear them, see their speaking ring, and stderr should print once per second:
   `voice-recv: user=<id> ssrc=<n> received=… decoded=… fec=… plc=… late=… level_db=-2x.x` and `voice-recv: mixer out_db=… queue_ms=60 underruns=0`.
   `decoded` must grow by ~50 per second while they speak; `peak_db` (loudest frame of the last second) above −60 means real audio, `level_db` is only the last frame.
   The first frame of each sender prints `voice-recv: first frame user=… dave_frame=true bytes=… opus_toc=0x…`; a frame that cannot be opened prints `voice-recv: decrypt failed user=… dave_frame=… keys=[…]: <reason>` (1st, 2nd, 4th, 8th… failure).
4. Check the user menu: the volume slider and "Mute" change only that person; the headset button silences everything (`deafened=true`, `out_db=-100`).

`PHOENIX_SOUND_LOG=1` also prints `voice-audio: engine input=… output=…` when the audio engine starts (or `audio engine failed: …`) and, once per second, `voice-net: … dave=… rtp_audio=… lost=… mapped=[ssrc:user] unmapped=[ssrc:held] decrypt_errors=…`. Reading it: `rtp_audio` stuck at 0 means no audio reaches the socket; `unmapped` growing means the SSRC was never named by op 5 / op 12; `decrypt_errors` growing means DAVE keys are missing; `output=None` means no speakers were opened.

DAVE key packages carry the lifetime the voice gateway requires (`not_before` 0, `not_after` u64 max, protocol.md « Key Packages »); with openmls' default 12-week lifetime the gateway never added Phoenix to the MLS group, so every sender stayed at « no key for sender » (user log of 358d46b7). `RUST_LOG=phoenix_voice=debug` now logs each DAVE opcode (21–30), the key package, merged commits, the welcome join (epoch, members) and each executed transition with the users that have a key; the `voice-net` line shows `dave_keys=[…]`.

The v0.1.0-beta.2 release (4fe939cc) predates the receive work (b647f9a7, 0ad2f8a3, eaf516a3): it drops the packets of every SSRC that op 5 / op 12 had not named yet and has no FEC, so it can stay silent; use a build from main.

Automated tests: `connection::receive_tests`, `audio::mixer::tests`, `rtp::jitter::tests`, `media::opus::tests`, `dave::session::tests`, `crypto::tests`.

Without the full app: `PHX_VOICE=1 PHX_CHANNEL=1574900893613039696 PHX_VOICE_HOLD=30000 PHOENIX_SOUND_LOG=1 int-bin/real_shots …` joins the test channel off screen with the mic muted and a synthetic input, stays 30 s, prints `voice hold t=… others=… speaking=… received=…` each second next to the `voice-recv:` lines, then leaves.

## QA capture from a virtual source (not validated for use yet)

Status: code and unit tests only. Nobody runs a capture with it until the coordinator has validated it. Generic recorders (`arecord`, `parecord`, `pw-record`, `ffmpeg -f pulse/alsa`…) and hand-made capture tests stay forbidden: on 2026-12-02 `arecord -D pipewire` with `PIPEWIRE_NODE` ignored the variable and recorded the real microphone.

`PHX_QA_CAPTURE_NODE=<exact source name>` replaces the microphone choice for every capture stream Phoenix opens (voice and voice messages, `audio::device::open_input`). It is honoured only in a QA context, when `PHX_QA_REAL` or `PHX_AUTOMATION` is set; anywhere else the mic stays closed and a warning is logged.

1. `audio::qa_capture::check` reads `pactl -f json list sinks` and `list sources` and accepts the name only if a source has exactly that name (no trimming, no case folding, no prefix match) and it is either
   - the monitor of a null sink: `monitor_of_sink` names a sink whose `factory.name` is `support.null-audio-sink`, the source itself also comes from that factory, and the name is `<sink>.monitor`, or
   - an `Audio/Source/Virtual` node.
   A node or its sink with any hardware marker (`device.api`, `api.alsa.path`, `api.alsa.card`, `alsa.card`, `api.bluez5.address`, `device.bus`, or a non-empty port list) is refused, even with the right class. `@DEFAULT_SOURCE@`, `input_default` and an empty value are refused as missing.
2. The stream does not go through cpal. `qa_capture::open` speaks the Pulse protocol directly (crate `pulseaudio`, pure Rust), looks the source up by exact name, and creates the record stream on that source index with the `no_move` flag (`PA_STREAM_DONT_MOVE`). When the source goes away the server kills the stream instead of moving it to the default source.
3. Nothing is sent before it is confirmed. Every buffer goes into a `Gate` with its capture time (monotonic, since the gate was created). Every 250 ms the watcher notes the time, then runs `validate`: the `check` above, the source still has the index the stream was opened on, and in `pactl -f json list source-outputs` every output whose `application.process.id` is our PID reads that index, with at least one such output. Only after a successful check are the buffers captured before that check started released to the encoder.
4. Any failure cuts for good: the pending buffers are destroyed unsent, later buffers are dropped, the stream is deleted, and `QA capture stream changed, moved or unconfirmed` is logged. Failures are: node missing or changed, node recreated with another index, our output moved to another source, our output not listed, and any `pactl` call that does not answer within 1 s (the child is killed).
5. Any refusal at open (missing node, near name, hardware, other class, `pactl` or the Pulse socket not available, non-Linux, not a QA context) logs `QA capture node refused, the mic stays closed` and returns no stream. There is no fallback to the default or to the configured microphone.

### QA host exemption (`capture_guard::allow_qa_node_only`)

Every automation host calls `capture_guard::forbid_devices()`, so `devices_allowed()` stays false: cpal input devices, the default-device fallback, the camera and screen capture are always refused. The real-account QA host (`automation_host` with `PHX_QA_REAL`) also calls `allow_qa_node_only()`. `capture_guard::input_route()` then returns `QaNodeOnly` only when `PHX_QA_REAL` and `PHX_QA_CAPTURE_NODE` are both set and non-empty; otherwise it returns `Denied`. In `QaNodeOnly`, `open_input` only ever calls `qa_capture::open` (no_move, source-output check, confirmed buffer, 1 s timeouts); if that refuses, nothing opens and it never reaches cpal. The demo host never gets the exemption. Unit tests: `capture_guard::tests` and `tests/capture_guard_qa.rs`.

The `voice_qa_node` scenario (`PHX_QA_ONLY=voice_qa_node PHX_QA_VOICE=1 scripts/qa/scenarios.py`) needs coordinator approval before any run. Its guards:
- The target is fixed in `qa.py`: voice channel `1574900893613039696` (`〢🔊・phoenix-vocal`) in guild `1369382919948210248`. `PHX_QA_DRY_VOICE` and `PHX_QA_DRY_GUILD` are ignored for voice. Before joining it checks `state.guild.id` and the `channels___1574900893613039696` row text in `ui_tree`, and stops otherwise.
- `GAP` never goes below 30 s (`qa.gap_from`, any lower or invalid `PHX_QA_GAP` gives 30), and `pace()` runs before every action: join, soundboard open, sound click, leave.
- The soundboard is reached only by exact ids from `ui_tree`: `voice-soundboard` (panel button) and `sb-sound-<section>-<index>` (picker tiles), both tagged in `phoenix-pickers-ui/src/soundboard_view.rs`. If the button or the tiles are missing the step is skipped.
- A `LogCursor` reads `logs` (2000-line window) from the scenario start, anchored on the last line seen, and checks every new line for 403, 429 or captcha, also on each second of the speaking-indicator wait. If the anchor drops out of the window it stops.
- It refuses without `PHX_QA_CAPTURE_NODE` in its own environment, and when the host `state` exposes `qa_capture_node` (true only if the host process has a non-empty `PHX_QA_CAPTURE_NODE`) it refuses unless that is true.
- Unit tests: `python3 -I scripts/qa/test_voice_guard.py`.

`audio::device::input_devices()` lists nothing (no PulseAudio, cpal or ALSA call) unless `input_route()` is `Devices` (`listed_inputs`, test `no_input_listing_unless_devices_are_allowed`).

Other cpal calls in Phoenix pin the ALSA host (`audio::device::host`, `phoenix-media` `alsa_host`). cpal's `pulseaudio` feature is no longer enabled.

Unit tests (`cargo test -p phoenix-voice --features audio qa_capture`): accepted null sink monitor and virtual source; missing node (absent, empty, `input_default`, `@DEFAULT_SOURCE@`, the sink name instead of its monitor, a monitor whose sink is gone); near names; hardware devices; other classes; our output on the right node (PID as string or number); output moved to the real mic while the node still exists (also one of two outputs moved, or no source field); no output of our PID; node recreated with another index; `pactl`-style command timeout (`sleep 5` killed after 1 s) and a timeout during a probe cutting the gate; buffers held until a check that started after their capture; a cut destroying the buffer without sending anything, even if confirmed later; the watcher cutting for good on the first failed probe; QA-context gating.

### scripts/qa/virtual-mic.sh

- `check`: loads `module-null-sink sink_name=phoenix-qa-src`, prints the sink and `phoenix-qa-src.monitor` from `pactl list short`, then removes it. No playback, no capture.
- `play [seconds]`: same sink, writes a 440 Hz mono WAV (48 kHz) to a temp dir and plays it with `pacat --playback --device=phoenix-qa-src`, then removes the sink. Phoenix would read it with `PHX_QA_CAPTURE_NODE=phoenix-qa-src.monitor`.
- `down`: removes a sink left behind.
- The cleanup trap is set before `load-module`, so an interruption during the load still removes the sink. Before unloading, the script kills every source output reading `phoenix-qa-src.monitor` (`pactl kill-source-output`). It refuses to start if the sink already exists.

Verified on 2026-12-02 with `check` only: the sink and its monitor appeared, then both were gone. No capture was opened.
