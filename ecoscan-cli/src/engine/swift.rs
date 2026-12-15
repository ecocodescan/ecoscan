use crate::engine::common::{AnalysisContext, CLexed};
use regex::Regex;
use std::sync::LazyLock;

static IDLE_TIMER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bisIdleTimerDisabled\s*=\s*true\b").unwrap());
static TIMER_SCHED_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bTimer\s*\.\s*scheduledTimer\s*\(").unwrap());
static CAPTURE_START_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*startRunning\s*\(").unwrap());
static LOC_START_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*startUpdatingLocation\s*\(").unwrap());
static MOTION_START_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*start(Accelerometer|Gyro|DeviceMotion|Magnetometer)Updates\s*\(").unwrap()
});
static AUDIO_REC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bAVAudioRecorder\s*\(").unwrap());
static BRIGHTNESS_IOS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bUIScreen\s*\.\s*main\s*\.\s*brightness\s*=").unwrap());
static BEST_ACCURACY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bdesiredAccuracy\s*=\s*kCLLocationAccuracyBest(?:ForNavigation)?\b").unwrap()
});
static HAPTIC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:UI(?:Impact|Notification|Selection)?FeedbackGenerator)\s*\(|\bkSystemSoundID_Vibrate\b").unwrap()
});
static TORCH_IOS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\btorchMode\s*=\s*\.on\b|\bsetTorchModeOn\s*\(").unwrap());
static PAUSE_LOC_FALSE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bpausesLocationUpdatesAutomatically\s*=\s*false\b").unwrap());
static ANIM_IOS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:UIView\s*\.\s*animate|UIView\s*\.\s*transition|CABasicAnimation|CAKeyframeAnimation|CATransition|withAnimation)\b|\.\s*(?:animation|transition)\s*\(").unwrap()
});

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, false, false);
    let full = &lex.code_only;

    let has_tolerance = full.contains(".tolerance");
    let has_stop_running = full.contains(".stopRunning(");
    let has_stop_loc = full.contains(".stopUpdatingLocation(");
    let has_stop_motion = full.contains(".stopAccelerometerUpdates")
        || full.contains(".stopGyroUpdates")
        || full.contains(".stopDeviceMotionUpdates")
        || full.contains(".stopMagnetometerUpdates");
    let has_audio_stop = full.contains(".stop(");
    let has_update_interval = full.contains("UpdateInterval");

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;

        if let Some(m) = IDLE_TIMER_RE.find(code_line) {
            ctx.report(
                "GCI505",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Setting `isIdleTimerDisabled = true` prevents screen sleep and drains iOS battery",
            );
        }

        if let Some(m) = TIMER_SCHED_RE.find(code_line) {
            if !has_tolerance {
                ctx.report(
                    "GCI509",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`Timer.scheduledTimer` created without configuring `.tolerance` for power coalescing",
                );
            }
        }

        if let Some(m) = CAPTURE_START_RE.find(code_line) {
            if full.contains("AVCaptureSession") && !has_stop_running {
                ctx.report(
                    "GCI512-SWIFT",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`AVCaptureSession.startRunning()` called without matching `stopRunning()` in file",
                );
            }
        }

        if let Some(m) = LOC_START_RE.find(code_line) {
            if !has_stop_loc {
                ctx.report(
                    "GCI513",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`CLLocationManager.startUpdatingLocation()` without matching `stopUpdatingLocation()`",
                );
            }
        }

        if let Some(m) = MOTION_START_RE.find(code_line) {
            if !has_stop_motion {
                ctx.report(
                    "GCI514",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`CMMotionManager` motion updates started without corresponding `stop*Updates()`",
                );
            }
            if !has_update_interval {
                ctx.report(
                    "GCI534",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`CMMotionManager` started without setting an explicit `*UpdateInterval`",
                );
            }
        }

        if let Some(m) = AUDIO_REC_RE.find(code_line) {
            if !has_audio_stop {
                ctx.report(
                    "GCI515",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`AVAudioRecorder` instantiated without matching `.stop()` cleanup",
                );
            }
        }

        if let Some(m) = BRIGHTNESS_IOS_RE.find(code_line) {
            ctx.report(
                "GCI522",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Overriding `UIScreen.main.brightness` disables adaptive brightness power savings",
            );
        }

        if let Some(m) = BEST_ACCURACY_RE.find(code_line) {
            ctx.report(
                "GCI524",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Using `kCLLocationAccuracyBest` activates high-power GPS continuously",
            );
        }

        if let Some(m) = HAPTIC_RE.find(code_line) {
            ctx.report(
                "GCI528-SWIFT",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Using `UIFeedbackGenerator` activates the iOS Haptic Engine; avoid unnecessary vibration",
            );
        }

        if let Some(m) = TORCH_IOS_RE.find(code_line) {
            ctx.report(
                "GCI530",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Programmatic camera torch usage drains device battery rapidly",
            );
        }

        if let Some(m) = PAUSE_LOC_FALSE_RE.find(code_line) {
            ctx.report(
                "GCI533",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Setting `pausesLocationUpdatesAutomatically = false` prevents iOS from pausing GPS when idle",
            );
        }

        if let Some(m) = ANIM_IOS_RE.find(code_line) {
            ctx.report(
                "GCI603",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "UIKit/SwiftUI animation detected; verify animation is essential to avoid unnecessary GPU/battery draw",
            );
        }
    }
}
