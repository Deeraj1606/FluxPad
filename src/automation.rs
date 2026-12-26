//! FluxPad v2.0 Automation & Workflow Engine.
//! Evaluates conditions (`If / Else`, active app, window title, media, volume, battery, time, flags)
//! and executes chained steps asynchronously with step-by-step toast progress.

use crate::{
    core::{Action, Condition, Workflow, WorkflowStep},
    win_actions,
};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

#[derive(Clone, Debug)]
pub struct RuntimeContext {
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    pub mic_muted: Option<bool>,
    pub active_exe: String,
    pub active_title: String,
    pub flags: Arc<Mutex<HashSet<String>>>,
}

impl RuntimeContext {
    pub fn snapshot(
        volume: Option<f32>,
        muted: Option<bool>,
        mic_muted: Option<bool>,
        active_exe: String,
        active_title: String,
        flags: Arc<Mutex<HashSet<String>>>,
    ) -> Self {
        Self {
            volume,
            muted,
            mic_muted,
            active_exe,
            active_title,
            flags,
        }
    }
}

fn current_hour() -> u8 {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        dow: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        ms: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(st: *mut SystemTime);
    }
    unsafe {
        let mut st = SystemTime {
            year: 0,
            month: 0,
            dow: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            ms: 0,
        };
        GetLocalTime(&mut st);
        st.hour as u8
    }
}

fn media_is_playing() -> bool {
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return false;
    };
    let Ok(mgr) = op.get() else { return false };
    let Ok(session) = mgr.GetCurrentSession() else {
        return false;
    };
    let Ok(info) = session.GetPlaybackInfo() else {
        return false;
    };
    let Ok(status) = info.PlaybackStatus() else {
        return false;
    };
    status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
}

pub fn eval_condition(cond: &Condition, ctx: &RuntimeContext) -> bool {
    match cond {
        Condition::ActiveAppContains(needle) => {
            let n = needle.trim().to_ascii_lowercase();
            if n.is_empty() {
                return true;
            }
            let live = win_actions::active_foreground_info();
            let exe = if live.exe.is_empty() {
                &ctx.active_exe
            } else {
                &live.exe
            };
            exe.to_ascii_lowercase().contains(&n)
        }
        Condition::WindowTitleContains(needle) => {
            let n = needle.trim().to_ascii_lowercase();
            if n.is_empty() {
                return true;
            }
            let live = win_actions::active_foreground_info();
            let title = if live.title.is_empty() {
                &ctx.active_title
            } else {
                &live.title
            };
            title.to_ascii_lowercase().contains(&n)
        }
        Condition::MediaIsPlaying => media_is_playing(),
        Condition::AudioIsMuted => ctx.muted.unwrap_or(false),
        Condition::MicIsMuted => ctx
            .mic_muted
            .or_else(win_actions::query_mic_muted)
            .unwrap_or(false),
        Condition::VolumeAbove(pct) => {
            let cur = ctx.volume.map(|v| (v * 100.0).round() as i32).unwrap_or(0);
            cur > *pct
        }
        Condition::VolumeBelow(pct) => {
            let cur = ctx.volume.map(|v| (v * 100.0).round() as i32).unwrap_or(0);
            cur < *pct
        }
        Condition::OnBattery => win_actions::query_power_state()
            .map(|(bat, _)| bat)
            .unwrap_or(false),
        Condition::TimeBetween {
            start_hour,
            end_hour,
        } => {
            let h = current_hour();
            if start_hour <= end_hour {
                h >= *start_hour && h < *end_hour
            } else {
                // Wraps past midnight (e.g. 20..6)
                h >= *start_hour || h < *end_hour
            }
        }
        Condition::FlagSet(name) => {
            let key = name.trim().to_ascii_lowercase();
            ctx.flags
                .lock()
                .map(|set| set.contains(&key))
                .unwrap_or(false)
        }
    }
}

pub fn run_workflow_async(
    workflow: Workflow,
    ctx: RuntimeContext,
    dispatch: impl Fn(Action) + Send + Sync + 'static,
    notify: impl Fn(String, bool) + Send + Sync + 'static,
) {
    thread::Builder::new()
        .name("fluxpad-workflow".into())
        .spawn(move || {
            let total = workflow.steps.len().max(1);
            let name = workflow.name.clone();
            let exec_steps = |steps: &[WorkflowStep],
                              depth: usize,
                              root: bool,
                              dispatch: &(dyn Fn(Action) + Send + Sync),
                              notify: &(dyn Fn(String, bool) + Send + Sync)| {
                fn inner(
                    steps: &[WorkflowStep],
                    depth: usize,
                    root: bool,
                    total: usize,
                    wf_name: &str,
                    ctx: &RuntimeContext,
                    dispatch: &(dyn Fn(Action) + Send + Sync),
                    notify: &(dyn Fn(String, bool) + Send + Sync),
                ) {
                    if depth > 6 {
                        notify("Workflow nesting limit reached".into(), false);
                        return;
                    }
                    for (idx, step) in steps.iter().enumerate() {
                        if root && total > 1 {
                            match step {
                                WorkflowStep::Notify(_) | WorkflowStep::DelayMs(_) => {}
                                _ => {
                                    notify(
                                        format!("Running {wf_name} · {}/{}", idx + 1, total),
                                        true,
                                    );
                                }
                            }
                        }
                        match step {
                            WorkflowStep::Do(action) => {
                                if !matches!(action, Action::None | Action::RunWorkflow { .. }) {
                                    dispatch(action.clone());
                                }
                            }
                            WorkflowStep::DelayMs(ms) => {
                                thread::sleep(Duration::from_millis((*ms).clamp(10, 30_000)));
                            }
                            WorkflowStep::Notify(msg) => {
                                if !msg.trim().is_empty() {
                                    notify(msg.trim().to_string(), true);
                                }
                            }
                            WorkflowStep::SetFlag { name, value } => {
                                let key = name.trim().to_ascii_lowercase();
                                if !key.is_empty() {
                                    if let Ok(mut set) = ctx.flags.lock() {
                                        if *value {
                                            set.insert(key);
                                        } else {
                                            set.remove(&key);
                                        }
                                    }
                                }
                            }
                            WorkflowStep::ToggleFlag(name) => {
                                let key = name.trim().to_ascii_lowercase();
                                if !key.is_empty() {
                                    if let Ok(mut set) = ctx.flags.lock() {
                                        if set.contains(&key) {
                                            set.remove(&key);
                                        } else {
                                            set.insert(key);
                                        }
                                    }
                                }
                            }
                            WorkflowStep::If {
                                condition,
                                then_steps,
                                else_steps,
                            } => {
                                if eval_condition(condition, ctx) {
                                    inner(
                                        then_steps,
                                        depth + 1,
                                        false,
                                        total,
                                        wf_name,
                                        ctx,
                                        dispatch,
                                        notify,
                                    );
                                } else {
                                    inner(
                                        else_steps,
                                        depth + 1,
                                        false,
                                        total,
                                        wf_name,
                                        ctx,
                                        dispatch,
                                        notify,
                                    );
                                }
                            }
                        }
                    }
                }
                inner(steps, depth, root, total, &name, &ctx, dispatch, notify);
            };
            exec_steps(&workflow.steps, 0, true, &dispatch, &notify);
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_numeric_and_flag_conditions() {
        let flags = Arc::new(Mutex::new(HashSet::new()));
        flags.lock().unwrap().insert("focus".into());
        let ctx = RuntimeContext::snapshot(
            Some(0.35),
            Some(false),
            Some(true),
            "Resolve.exe".into(),
            "Timeline 1".into(),
            flags,
        );
        assert!(eval_condition(&Condition::VolumeBelow(50), &ctx));
        assert!(!eval_condition(&Condition::VolumeAbove(50), &ctx));
        assert!(eval_condition(&Condition::MicIsMuted, &ctx));
        assert!(!eval_condition(&Condition::AudioIsMuted, &ctx));
        assert!(eval_condition(&Condition::FlagSet("FOCUS".into()), &ctx));
        assert!(!eval_condition(&Condition::FlagSet("meeting".into()), &ctx));
    }
}
