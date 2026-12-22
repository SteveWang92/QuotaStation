//! The application's own sense of time: the zone every hour and day bucket is keyed in and
//! every time is shown in, and how far this computer's clock is off.
//!
//! Instants are stored in UTC and need no zone. Only a bucket key — the local hour or day
//! a piece of usage belongs to — and a displayed time do, and both follow the zone chosen
//! in Settings, or the Windows zone when none is chosen. A computer whose Windows zone is
//! wrong can therefore still show the right times and exchange usage with the others.
//!
//! A wrong clock is a different fault, and no zone repairs it: countdowns run against it and
//! a reading dated by it no longer lines up with the server's reset times. Providers publish
//! no server time, so when the user opts in, the offset is measured against internet time
//! with one SNTP request — the only request QuotaStation sends on its own, carrying no user
//! data — and [`now`] applies it.
//!
//! [`now`] is a reference time carried forward by a monotonic clock that nothing can set, so
//! a change to the system clock moves nothing until the core accepts it. [`look`] compares the
//! two clocks; `docs/architecture.md` (Clock check) owns what a move leads to.

use std::{
    net::UdpSocket,
    sync::{
        Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result};
use jiff::{SignedDuration, Timestamp, civil::Date, tz::TimeZone};

/// The zone chosen in Settings; `None` follows Windows.
static CHOSEN: RwLock<Option<TimeZone>> = RwLock::new(None);

#[cfg(test)]
thread_local! {
    /// A zone one test sets for itself. The test runtime keeps a test on its own thread, so
    /// tests running beside it keep the zone they expect.
    static TEST_ZONE: std::cell::RefCell<Option<TimeZone>> = const { std::cell::RefCell::new(None) };
}

/// The zone every bucket and every displayed time follows.
pub fn zone() -> TimeZone {
    #[cfg(test)]
    if let Some(zone) = TEST_ZONE.with(|zone| zone.borrow().clone()) {
        return zone;
    }
    CHOSEN.read().ok().and_then(|chosen| chosen.clone()).unwrap_or_else(TimeZone::system)
}

/// The IANA name of [`zone`], which is what a parser is handed and what a shared file
/// records its buckets in.
pub fn zone_name() -> String {
    name_of(&zone())
}

/// The IANA name of the Windows zone, for the settings entry that follows it.
pub fn system_zone_name() -> String {
    name_of(&TimeZone::system())
}

fn name_of(zone: &TimeZone) -> String {
    zone.iana_name().unwrap_or("UTC").to_string()
}

/// A zone named in Settings. An unknown name is refused rather than quietly replaced by
/// the Windows zone, which is exactly the zone a person choosing one is getting away from.
pub fn resolve(name: &str) -> Result<TimeZone> {
    TimeZone::get(name).with_context(|| format!("{name} is not a known time zone"))
}

/// Makes a choice from Settings the zone in force.
pub fn choose(name: Option<&str>) -> Result<()> {
    let chosen = name.map(resolve).transpose()?;
    if let Ok(mut current) = CHOSEN.write() {
        *current = chosen;
    }
    Ok(())
}

/// Today's date in [`zone`].
pub fn today() -> Date {
    now().to_zoned(zone()).date()
}

/// The instant a local day begins in [`zone`]. A day that begins inside a gap — a DST
/// change at midnight — begins at the first instant after it.
pub fn day_start(date: Date) -> Result<i64> {
    Ok(date.to_zoned(zone())?.timestamp().as_second())
}

/// The local day an instant falls on, as `YYYY-MM-DD`.
pub fn day_key(epoch: i64) -> Option<String> {
    Some(Timestamp::from_second(epoch).ok()?.to_zoned(zone()).date().to_string())
}

/// The local hour an instant falls in, as `YYYY-MM-DDTHH:00`.
pub fn hour_key(epoch: i64) -> Option<String> {
    crate::providers::hours::hour_key(epoch.checked_mul(1_000)?, &zone())
}

/// How far the system clock may move against the monotonic one between two looks and still
/// count as the same clock: wider than any step Windows time sync makes, and the two minutes
/// past which the interface calls a clock wrong.
pub const MOVE_TOLERANCE_MS: i64 = 120_000;

/// The time [`now`] is carried forward from: a moment of trusted time and the monotonic
/// reading taken with it.
#[derive(Debug, Clone, Copy)]
struct Reference {
    trusted_ms: i64,
    monotonic_ms: i64,
    /// Measured against internet time, rather than taken from the system clock.
    checked: bool,
}

/// What happened to the clock, recorded so a stretch of uncertain time can be found later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockEventKind {
    /// The system clock moved against the monotonic one.
    Moved,
    /// A check against internet time measured the offset.
    Checked,
    /// The system clock came back to the trusted time.
    Returned,
    /// The user accepted the system clock's new time.
    Confirmed,
}

impl ClockEventKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Moved => "moved",
            Self::Checked => "checked",
            Self::Returned => "returned",
            Self::Confirmed => "confirmed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockEvent {
    pub kind: ClockEventKind,
    /// The trusted time it happened at, in Unix milliseconds.
    pub at_ms: i64,
    /// How far the system clock then sat ahead of the trusted time.
    pub system_ahead_ms: i64,
}

/// Why nothing timestamped is being recorded: the system clock moved while it was the only
/// reference, so which of the two times is right is not known yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hold {
    /// The trusted time the move was found at, in Unix milliseconds.
    pub since_ms: i64,
    /// How far the system clock sits ahead of the trusted time.
    pub system_ahead_ms: i64,
}

#[derive(Debug)]
struct Clock {
    /// `None` until the first look, when the system clock is all there is.
    reference: Option<Reference>,
    /// How far the system clock sat ahead of the trusted time at the last accepted look.
    system_ahead_ms: i64,
    hold: Option<Hold>,
    events: Vec<ClockEvent>,
}

impl Clock {
    const fn new() -> Self {
        Self { reference: None, system_ahead_ms: 0, hold: None, events: Vec::new() }
    }

    fn trusted_ms(&self, system_ms: i64, monotonic_ms: i64) -> i64 {
        self.reference.map_or(system_ms, |reference| {
            reference.trusted_ms + (monotonic_ms - reference.monotonic_ms)
        })
    }

    fn take_reference(
        &mut self,
        trusted_ms: i64,
        system_ms: i64,
        monotonic_ms: i64,
        checked: bool,
    ) {
        self.reference = Some(Reference { trusted_ms, monotonic_ms, checked });
        self.system_ahead_ms = system_ms - trusted_ms;
    }

    fn record(&mut self, kind: ClockEventKind, trusted_ms: i64, system_ms: i64) {
        self.events.push(ClockEvent {
            kind,
            at_ms: trusted_ms,
            system_ahead_ms: system_ms - trusted_ms,
        });
    }

    /// One comparison of the two clocks; true when the system clock moved and a check
    /// against internet time should run now.
    ///
    /// A system clock that kept pace is followed, so the trusted time takes Windows time
    /// sync's small corrections; a checked reference is kept, being the better of the two.
    /// A move against a checked reference changes nothing but what the next look compares
    /// against. A move against the system clock itself holds every timestamped write until a
    /// check, the clock coming back, or the user settles which time is right.
    fn look(&mut self, system_ms: i64, monotonic_ms: i64) -> bool {
        let trusted_ms = self.trusted_ms(system_ms, monotonic_ms);
        let in_line = (system_ms - trusted_ms - self.system_ahead_ms).abs() <= MOVE_TOLERANCE_MS;
        let checked = self.reference.is_some_and(|reference| reference.checked);
        if let Some(hold) = &mut self.hold {
            if in_line {
                self.hold = None;
                self.take_reference(system_ms, system_ms, monotonic_ms, false);
                self.record(ClockEventKind::Returned, system_ms, system_ms);
            } else {
                // Moved again while held: the time the user would accept is the latest one.
                hold.system_ahead_ms = system_ms - trusted_ms;
            }
            return false;
        }
        if in_line {
            if !checked {
                self.take_reference(system_ms, system_ms, monotonic_ms, false);
            }
            return false;
        }
        self.record(ClockEventKind::Moved, trusted_ms, system_ms);
        if checked {
            self.system_ahead_ms = system_ms - trusted_ms;
        } else {
            self.hold =
                Some(Hold { since_ms: trusted_ms, system_ahead_ms: system_ms - trusted_ms });
        }
        true
    }

    /// A measured offset: internet time becomes the reference, which settles any hold.
    fn checked(&mut self, offset_ms: i64, system_ms: i64, monotonic_ms: i64) {
        let trusted_ms = system_ms + offset_ms;
        self.take_reference(trusted_ms, system_ms, monotonic_ms, true);
        self.hold = None;
        self.record(ClockEventKind::Checked, trusted_ms, system_ms);
    }

    /// The check switched off: the system clock is the reference again, unless a hold is
    /// waiting to learn whether it is right.
    fn check_off(&mut self, system_ms: i64, monotonic_ms: i64) {
        if self.hold.is_none() {
            self.take_reference(system_ms, system_ms, monotonic_ms, false);
        }
    }

    /// The user's word that the system clock is right; false when nothing was held.
    fn confirm(&mut self, system_ms: i64, monotonic_ms: i64) -> bool {
        if self.hold.take().is_none() {
            return false;
        }
        self.take_reference(system_ms, system_ms, monotonic_ms, false);
        self.record(ClockEventKind::Confirmed, system_ms, system_ms);
        true
    }
}

static CLOCK: Mutex<Clock> = Mutex::new(Clock::new());

fn with_clock<T>(apply: impl FnOnce(&mut Clock, i64, i64) -> T) -> T {
    let system_ms = Timestamp::now().as_millisecond();
    let monotonic_ms = monotonic_ms();
    let mut clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    apply(&mut clock, system_ms, monotonic_ms)
}

/// Milliseconds since Windows started, counting time asleep or hibernating as the system
/// clock does; unlike the system clock, nothing can set it.
#[cfg(windows)]
pub fn monotonic_ms() -> i64 {
    // SAFETY: GetTickCount64 takes nothing and only reads a counter.
    let ticks = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    ticks as i64
}

#[cfg(not(windows))]
pub fn monotonic_ms() -> i64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as i64
}

/// Compares the system clock with the monotonic one; true when it moved and a check
/// against internet time should run now.
pub fn look() -> bool {
    with_clock(|clock, system_ms, monotonic_ms| clock.look(system_ms, monotonic_ms))
}

/// Why timestamped writes are held, or `None` while the time is trusted.
pub fn held() -> Option<Hold> {
    CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).hold
}

/// Accepts the system clock's time as right; false when nothing was held.
pub fn confirm() -> bool {
    with_clock(|clock, system_ms, monotonic_ms| clock.confirm(system_ms, monotonic_ms))
}

/// What happened to the clock since the last call, oldest first.
pub fn take_events() -> Vec<ClockEvent> {
    std::mem::take(&mut CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).events)
}

/// Moves on each time the check is switched off, so a measurement already in flight when it
/// was lands on nothing instead of restoring an offset the user has just turned off.
static SWITCHED_OFF: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
thread_local! {
    /// The offset a test reads, kept to its own thread for the same reason as the zone.
    static TEST_OFFSET_MS: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// The last check's outcome, for Diagnostics.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockCheck {
    /// When the offset was last measured.
    pub last_checked_at: Option<String>,
    /// Why the last attempt measured nothing, which leaves the previous offset in force.
    pub error: Option<String>,
}

static CHECK: RwLock<ClockCheck> = RwLock::new(ClockCheck { last_checked_at: None, error: None });

/// Standard SNTP on the port every time server answers.
const TIME_SERVER: &str = "time.windows.com:123";
/// UDP reports nothing when an answer never comes, so the wait is bounded.
const TIME_SERVER_TIMEOUT: Duration = Duration::from_secs(5);
/// How far the system clock may step during a check before its answer is discarded: above the
/// tick count's resolution, and well inside [`MOVE_TOLERANCE_MS`].
const CHECK_STEP_TOLERANCE_MS: i64 = 1_000;
/// Seconds from the NTP epoch, 1900, to the Unix one.
const NTP_UNIX_OFFSET: i64 = 2_208_988_800;
const NTP_PACKET_LEN: usize = 48;

/// How far the trusted time sits ahead of the system clock, in milliseconds: add it to the
/// system clock for [`now`]. Zero while the system clock is the reference and has not moved.
pub fn offset_ms() -> i64 {
    #[cfg(test)]
    return TEST_OFFSET_MS.with(std::cell::Cell::get);
    #[cfg(not(test))]
    with_clock(|clock, system_ms, monotonic_ms| {
        clock.trusted_ms(system_ms, monotonic_ms) - system_ms
    })
}

#[cfg(test)]
fn store_offset(offset_ms: i64) {
    TEST_OFFSET_MS.with(|current| current.set(offset_ms));
}

/// The trusted time. This is what a reading is dated by and what a server's reset time is
/// compared against; a time the clients wrote into their own logs is left as they wrote it,
/// because the offset at that moment is unknown.
pub fn now() -> Timestamp {
    Timestamp::now()
        .checked_add(SignedDuration::from_millis(offset_ms()))
        .unwrap_or_else(|_| Timestamp::now())
}

pub fn last_check() -> ClockCheck {
    CHECK.read().map(|check| check.clone()).unwrap_or_default()
}

/// Measures the offset when the check is on, and forgets it when it is off. A failed
/// measurement leaves the previous offset in force and reports why.
pub async fn refresh_offset(enabled: bool) {
    refresh_offset_with(enabled, query_offset).await;
}

async fn refresh_offset_with(enabled: bool, query: fn() -> Result<i64>) {
    if !enabled {
        SWITCHED_OFF.fetch_add(1, Ordering::Relaxed);
        #[cfg(test)]
        store_offset(0);
        with_clock(|clock, system_ms, monotonic_ms| clock.check_off(system_ms, monotonic_ms));
        if let Ok(mut check) = CHECK.write() {
            *check = ClockCheck::default();
        }
        return;
    }
    let switched_off = SWITCHED_OFF.load(Ordering::Relaxed);
    let started = with_clock(|_, system_ms, monotonic_ms| system_ms - monotonic_ms);
    let measured = tokio::task::spawn_blocking(query)
        .await
        .map_err(anyhow::Error::from)
        .and_then(|result| result)
        .and_then(|offset| {
            // The offset is measured with the system clock at both ends, so a step in
            // between makes it wrong by up to the whole step.
            let ended = with_clock(|_, system_ms, monotonic_ms| system_ms - monotonic_ms);
            anyhow::ensure!(
                (ended - started).abs() <= CHECK_STEP_TOLERANCE_MS,
                "the system clock changed during the check"
            );
            Ok(offset)
        });
    if SWITCHED_OFF.load(Ordering::Relaxed) != switched_off {
        return;
    }
    match measured {
        Ok(offset) => {
            #[cfg(test)]
            store_offset(offset);
            with_clock(|clock, system_ms, monotonic_ms| {
                clock.checked(offset, system_ms, monotonic_ms);
            });
            let checked_at = now().to_string();
            crate::log::write(format!("clock checked against internet time: offset {offset}ms"));
            if let Ok(mut check) = CHECK.write() {
                *check = ClockCheck { last_checked_at: Some(checked_at), error: None };
            }
        }
        Err(error) => {
            let message = crate::sanitize::sanitize_error(&error.to_string(), "Clock check failed");
            crate::log::write(format!("clock check failed: {message}"));
            if let Ok(mut check) = CHECK.write() {
                check.error = Some(message);
            }
        }
    }
}

/// One SNTP exchange: client mode, version 4, with this computer's time as the transmit
/// timestamp, which the server hands back so the answer can be matched to the request.
fn query_offset() -> Result<i64> {
    let socket = UdpSocket::bind("0.0.0.0:0").context("open a UDP socket")?;
    socket.set_read_timeout(Some(TIME_SERVER_TIMEOUT))?;
    socket.connect(TIME_SERVER).context("reach the time server")?;
    let mut request = [0u8; NTP_PACKET_LEN];
    request[0] = 0b00_100_011;
    let sent_at = Timestamp::now();
    let sent = to_ntp(sent_at);
    request[40..48].copy_from_slice(&sent);
    socket.send(&request).context("send the time request")?;
    let mut response = [0u8; 128];
    let length = socket.recv(&mut response).context("no answer from the time server")?;
    let received_at = Timestamp::now();
    parse_response(
        &response[..length],
        sent,
        sent_at.as_millisecond(),
        received_at.as_millisecond(),
    )
}

fn to_ntp(timestamp: Timestamp) -> [u8; 8] {
    let seconds = (timestamp.as_second() + NTP_UNIX_OFFSET) as u32;
    let fraction = ((i64::from(timestamp.subsec_nanosecond()) << 32) / 1_000_000_000) as u32;
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&seconds.to_be_bytes());
    bytes[4..].copy_from_slice(&fraction.to_be_bytes());
    bytes
}

/// An NTP timestamp as Unix milliseconds. The 32-bit seconds field wraps in 2036; the era
/// it belongs to is the one nearest this computer's own clock.
fn ntp_millis(bytes: &[u8], near_ms: i64) -> i64 {
    let seconds = i64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    let fraction = i64::from(u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]));
    let era = 1_i64 << 32;
    let near = near_ms.div_euclid(1_000) + NTP_UNIX_OFFSET;
    let seconds = seconds + era * ((near - seconds + era / 2).div_euclid(era));
    (seconds - NTP_UNIX_OFFSET) * 1_000 + ((fraction * 1_000 + (1 << 31)) >> 32)
}

/// The offset a server's answer implies: `((t2 − t1) + (t3 − t4)) / 2`, where t1 and t4
/// are when this computer sent and received and t2 and t3 when the server did.
fn parse_response(response: &[u8], sent: [u8; 8], t1: i64, t4: i64) -> Result<i64> {
    anyhow::ensure!(response.len() >= NTP_PACKET_LEN, "the time server's answer was truncated");
    let leap = response[0] >> 6;
    let mode = response[0] & 0b111;
    let stratum = response[1];
    anyhow::ensure!(mode == 4 && leap != 3, "the time server answered as an unsynchronised server");
    anyhow::ensure!((1..=15).contains(&stratum), "the time server declined to answer");
    anyhow::ensure!(response[24..32] == sent, "the time server answered a different request");
    let t2 = ntp_millis(&response[32..40], t1);
    let t3 = ntp_millis(&response[40..48], t1);
    Ok(((t2 - t1) + (t3 - t4)) / 2)
}

#[cfg(test)]
pub fn set_offset_for_test(offset_ms: i64) {
    store_offset(offset_ms);
}

#[cfg(test)]
pub fn set_for_test(name: Option<&str>) {
    let zone = name.map(|name| resolve(name).expect("a known test zone"));
    TEST_ZONE.with(|current| *current.borrow_mut() = zone);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_zone_is_refused() {
        assert!(resolve("Mars/Olympus_Mons").is_err());
        assert!(resolve("Australia/Sydney").is_ok());
    }

    #[test]
    fn bucket_keys_follow_the_chosen_zone_across_a_daylight_saving_change() {
        set_for_test(Some("Australia/Sydney"));
        // Sydney leaves daylight saving at 03:00 on 5 April 2026, repeating the 02:00 hour.
        let before = "2026-04-04T15:30:00Z".parse::<Timestamp>().unwrap().as_second();
        let after = "2026-04-04T16:30:00Z".parse::<Timestamp>().unwrap().as_second();
        assert_eq!(hour_key(before).as_deref(), Some("2026-04-05T02:00"));
        assert_eq!(hour_key(after).as_deref(), Some("2026-04-05T02:00"));
        assert_eq!(day_key(before).as_deref(), Some("2026-04-05"));
        let day = "2026-04-05".parse::<Date>().unwrap();
        let next = day.tomorrow().unwrap();
        assert_eq!(day_start(next).unwrap() - day_start(day).unwrap(), 25 * 3_600);
        set_for_test(None);
    }

    /// A server answer seven minutes behind this computer, taking 40 ms each way.
    fn answer(sent: [u8; 8], server_ms: i64) -> [u8; NTP_PACKET_LEN] {
        let mut response = [0u8; NTP_PACKET_LEN];
        response[0] = 0b00_100_100;
        response[1] = 2;
        response[24..32].copy_from_slice(&sent);
        let at = |ms: i64| to_ntp(Timestamp::from_millisecond(ms).unwrap());
        response[32..40].copy_from_slice(&at(server_ms));
        response[40..48].copy_from_slice(&at(server_ms + 2));
        response
    }

    #[test]
    fn a_recorded_answer_gives_the_offset_of_this_computers_clock() {
        let t1 = 1_800_000_000_000;
        let sent = to_ntp(Timestamp::from_millisecond(t1).unwrap());
        // The server received at t1 + 40 ms of true time, which is 7 minutes behind ours.
        let response = answer(sent, t1 + 40 - 420_000);
        let offset = parse_response(&response, sent, t1, t1 + 82).expect("a valid answer");
        assert_eq!(offset, -420_000, "this clock is seven minutes fast");
    }

    #[test]
    fn an_answer_to_another_request_is_refused() {
        let t1 = 1_800_000_000_000;
        let sent = to_ntp(Timestamp::from_millisecond(t1).unwrap());
        let other = to_ntp(Timestamp::from_millisecond(t1 - 1_000).unwrap());
        assert!(parse_response(&answer(other, t1), sent, t1, t1 + 80).is_err());
    }

    #[test]
    fn a_measured_offset_corrects_the_time_readings_are_dated_by() {
        set_offset_for_test(-420_000);
        let corrected = now().as_millisecond();
        let local = Timestamp::now().as_millisecond();
        set_offset_for_test(0);
        assert!((local - corrected - 420_000).abs() < 1_000);
    }

    /// Sends one real request to the time server. Ignored by default because it needs the
    /// network; run it with `cargo test time_server -- --ignored --nocapture` after
    /// changing the exchange.
    #[tokio::test]
    #[ignore = "sends a real SNTP request"]
    async fn the_time_server_answers_with_a_plausible_offset() {
        let offset = tokio::task::spawn_blocking(query_offset)
            .await
            .expect("the query ran")
            .expect("the time server answered");
        println!("offset {offset}ms");
        assert!(offset.abs() < 3_600_000);
    }

    #[tokio::test]
    async fn with_the_check_off_no_request_is_sent_and_the_offset_is_forgotten() {
        set_offset_for_test(90_000);
        refresh_offset_with(false, || panic!("no request may be sent with the check off")).await;
        assert_eq!(offset_ms(), 0);
    }

    #[tokio::test]
    async fn a_measurement_finishing_after_the_check_is_switched_off_is_discarded() {
        let slow_answer = || {
            std::thread::sleep(Duration::from_millis(200));
            Ok(90_000)
        };
        let switch_off = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            refresh_offset_with(false, || unreachable!()).await;
        };
        tokio::join!(refresh_offset_with(true, slow_answer), switch_off);
        assert_eq!(offset_ms(), 0);
    }

    const MINUTE: i64 = 60_000;
    const DAY: i64 = 24 * 60 * MINUTE;
    /// A moment of true time the clocks below start from.
    const START: i64 = 1_800_000_000_000;

    /// A clock that has looked once, at `START` on the system clock and nought on the
    /// monotonic one.
    fn started() -> Clock {
        let mut clock = Clock::new();
        assert!(!clock.look(START, 0));
        clock
    }

    #[test]
    fn a_system_clock_that_keeps_pace_is_followed_and_holds_nothing() {
        let mut clock = started();
        // Windows time sync nudges the clock by a few seconds between looks.
        assert!(!clock.look(START + MINUTE + 3_000, MINUTE));
        assert_eq!(clock.trusted_ms(START + MINUTE + 3_000, MINUTE), START + MINUTE + 3_000);
        assert_eq!(clock.hold, None);
        assert!(clock.events.is_empty());
    }

    #[test]
    fn a_moved_system_clock_holds_writes_until_it_comes_back() {
        let mut clock = started();
        // Set three weeks back, half a minute after the first look.
        let wrong = START + 30_000 - 21 * DAY;
        assert!(clock.look(wrong, 30_000), "a move asks for a check");
        assert_eq!(clock.trusted_ms(wrong, 30_000), START + 30_000, "the trusted time runs on");
        let hold = clock.hold.expect("timestamped writes are held");
        assert_eq!(hold.since_ms, START + 30_000);
        assert_eq!(hold.system_ahead_ms, -21 * DAY);

        // Still wrong a minute later: still held, and no second move is recorded.
        assert!(!clock.look(wrong + MINUTE, 90_000));
        assert!(clock.hold.is_some());
        // Moved again, three hours fast this time: the hold describes the time on the clock.
        assert!(!clock.look(START + 100_000 + 3 * 60 * MINUTE, 100_000));
        assert_eq!(clock.hold.map(|hold| hold.system_ahead_ms), Some(3 * 60 * MINUTE));

        // Put right again.
        assert!(!clock.look(START + 2 * MINUTE, 2 * MINUTE));
        assert_eq!(clock.hold, None);
        let kinds: Vec<_> = clock.events.iter().map(|event| event.kind).collect();
        assert_eq!(kinds, [ClockEventKind::Moved, ClockEventKind::Returned]);
    }

    #[test]
    fn a_check_settles_a_hold_and_its_time_outlasts_a_later_move() {
        let mut clock = started();
        let ahead = START + MINUTE + 24 * DAY;
        assert!(clock.look(ahead, MINUTE));
        // Internet time says the system clock is 24 days fast.
        clock.checked(-24 * DAY, ahead, MINUTE);
        assert_eq!(clock.hold, None);
        assert_eq!(clock.trusted_ms(ahead + MINUTE, 2 * MINUTE), START + 2 * MINUTE);

        // Put back while the stale offset would still apply: the trusted time is unmoved and
        // nothing is held, because the checked reference never followed the system clock.
        let right = START + 3 * MINUTE;
        assert!(clock.look(right, 3 * MINUTE));
        assert_eq!(clock.trusted_ms(right, 3 * MINUTE), right);
        assert_eq!(clock.hold, None);
        // The new distance is what the next look compares against.
        assert!(!clock.look(right + MINUTE, 4 * MINUTE));
    }

    #[test]
    fn the_user_can_accept_the_moved_time() {
        let mut clock = started();
        let corrected = START + MINUTE + 3 * 60 * MINUTE;
        assert!(clock.look(corrected, MINUTE));
        assert!(clock.confirm(corrected, MINUTE));
        assert_eq!(clock.hold, None);
        assert_eq!(clock.trusted_ms(corrected + MINUTE, 2 * MINUTE), corrected + MINUTE);
        assert!(!clock.confirm(corrected + MINUTE, 2 * MINUTE), "nothing is left to accept");
    }

    #[test]
    fn switching_the_check_off_keeps_a_hold_waiting() {
        let mut clock = started();
        assert!(clock.look(START + MINUTE - DAY, MINUTE));
        clock.check_off(START + MINUTE - DAY, MINUTE);
        assert!(clock.hold.is_some());
    }
}
