use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use xiaomi_s200::{RegisteredScale, RegistrationStep};

pub(super) struct SetupRequest(Arc<AtomicBool>);

impl SetupRequest {
    pub(super) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub(super) enum SetupUpdate {
    Step(RegistrationStep),
    SignInLink(String),
    Finished(io::Result<RegisteredScale>),
}

pub(super) enum SetupDialog {
    Running(SetupAttempt),
    Finished(io::Result<RegisteredScale>),
}

pub(super) struct SetupAttempt {
    cancelled: Arc<AtomicBool>,
    step: Option<RegistrationStep>,
    sign_in_link: Option<String>,
}

impl SetupDialog {
    pub(super) fn start(commands: &Sender<SetupRequest>) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        if commands.send(SetupRequest(Arc::clone(&cancelled))).is_err() {
            return Self::Finished(Err(io::Error::other(
                "The Bluetooth worker is unavailable.",
            )));
        }
        Self::Running(SetupAttempt {
            cancelled,
            step: None,
            sign_in_link: None,
        })
    }

    pub(super) fn receive(&mut self, update: SetupUpdate) {
        match (self, update) {
            (Self::Running(attempt), SetupUpdate::Step(step)) => {
                attempt.step = Some(step);
                if step != RegistrationStep::BrowserSignIn {
                    attempt.sign_in_link = None;
                }
            }
            (Self::Running(attempt), SetupUpdate::SignInLink(link)) => {
                attempt.sign_in_link = Some(link);
            }
            (dialog, SetupUpdate::Finished(result)) => *dialog = Self::Finished(result),
            _ => {}
        }
    }

    pub(super) fn view(&self) -> SetupView<'_> {
        match self {
            Self::Running(attempt) => SetupView {
                message: attempt.status().into(),
                detail: String::new(),
                link: attempt.sign_in_link.as_deref(),
                can_cancel: attempt.can_cancel(),
                finished: false,
                failed: false,
            },
            Self::Finished(result) => {
                let (message, detail, failed) = match result {
                    Ok(scale) => (
                        format!("Setup complete for {}.", scale.address()),
                        "Step on the scale to see your weight.".into(),
                        false,
                    ),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                        ("Setup canceled.".into(), String::new(), false)
                    }
                    Err(error) => ("Couldn’t set up the scale".into(), error.to_string(), true),
                };
                SetupView {
                    message,
                    detail,
                    link: None,
                    can_cancel: false,
                    finished: true,
                    failed,
                }
            }
        }
    }

    pub(super) fn cancel(&self) {
        if let Self::Running(attempt) = self
            && attempt.can_cancel()
        {
            attempt.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

pub(super) struct SetupView<'a> {
    pub(super) message: String,
    pub(super) detail: String,
    pub(super) link: Option<&'a str>,
    pub(super) can_cancel: bool,
    pub(super) finished: bool,
    pub(super) failed: bool,
}

impl SetupAttempt {
    fn can_cancel(&self) -> bool {
        !self.cancelled.load(Ordering::Relaxed)
            && matches!(
                self.step,
                None | Some(
                    RegistrationStep::BrowserSignIn
                        | RegistrationStep::EuropeApi
                        | RegistrationStep::ScaleDiscovery
                )
            )
    }

    fn status(&self) -> &'static str {
        if self.cancelled.load(Ordering::Relaxed) {
            return "Canceling setup…";
        }
        match self.step {
            None => "Waiting for the Bluetooth monitor to pause…",
            Some(RegistrationStep::BrowserSignIn) if self.sign_in_link.is_some() => {
                "Sign in on Xiaomi’s website, then return here."
            }
            Some(RegistrationStep::BrowserSignIn) => "Requesting a Xiaomi sign-in link…",
            Some(RegistrationStep::EuropeApi) => "Checking your Xiaomi session…",
            Some(RegistrationStep::ScaleDiscovery) => {
                "Xiaomi sign-in is complete. Step on the S200 now to wake it. Keep it near this PC during the 30-second Bluetooth scan."
            }
            Some(RegistrationStep::BluetoothKeyExchange) => {
                "Connecting to the scale over Bluetooth…"
            }
            Some(RegistrationStep::AllocateDeviceId) => {
                "Registering the Bluetooth token with Xiaomi…"
            }
            Some(RegistrationStep::RequestCertificate) => {
                "Requesting Xiaomi’s signed setup authorization…"
            }
            Some(RegistrationStep::FinishSetup) => {
                "Sending authorization and waiting for the scale to confirm…"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use xiaomi_s200::test_fixtures::{fixture_registration, scale};

    #[test]
    fn progresses_through_sign_in_and_the_scale_scan() {
        let (commands, requests) = mpsc::channel();
        let mut dialog = SetupDialog::start(&commands);
        let request = requests.try_recv().unwrap();
        assert!(!request.is_cancelled());
        assert!(dialog.view().can_cancel);

        dialog.receive(SetupUpdate::Step(RegistrationStep::BrowserSignIn));
        dialog.receive(SetupUpdate::SignInLink(
            "https://account.xiaomi.com/test".into(),
        ));
        let view = dialog.view();
        assert_eq!(view.link, Some("https://account.xiaomi.com/test"));
        assert!(view.message.contains("Sign in on Xiaomi"));
        assert!(view.can_cancel);

        dialog.receive(SetupUpdate::Step(RegistrationStep::ScaleDiscovery));
        assert!(dialog.view().link.is_none());
        assert!(dialog.view().message.contains("30-second Bluetooth scan"));
        dialog.cancel();
        assert!(request.is_cancelled());
        assert!(!dialog.view().can_cancel);
        assert!(dialog.view().message.contains("Canceling"));

        dialog.receive(SetupUpdate::Finished(Err(io::Error::from(
            io::ErrorKind::Interrupted,
        ))));
        let view = dialog.view();
        assert!(view.finished);
        assert!(!view.failed);
        assert_eq!(view.message, "Setup canceled.");
    }

    #[test]
    fn presents_setup_progress_and_success_or_failure_details() {
        let (sender, requests) = mpsc::channel();
        let mut dialog = SetupDialog::start(&sender);
        let request = requests.recv().unwrap();
        assert!(dialog.view().message.contains("monitor to pause"));
        for (step, text) in [
            (
                RegistrationStep::BrowserSignIn,
                "Requesting a Xiaomi sign-in link",
            ),
            (
                RegistrationStep::BluetoothKeyExchange,
                "Connecting to the scale",
            ),
            (
                RegistrationStep::AllocateDeviceId,
                "Registering the Bluetooth token",
            ),
            (
                RegistrationStep::RequestCertificate,
                "signed setup authorization",
            ),
            (
                RegistrationStep::FinishSetup,
                "waiting for the scale to confirm",
            ),
        ] {
            dialog.receive(SetupUpdate::Step(step));
            assert!(dialog.view().message.contains(text));
        }
        let view = dialog.view();
        assert!(!view.can_cancel);
        dialog.cancel();
        assert!(!request.is_cancelled());

        let result = fixture_registration(scale(7, true, true).address(), "fixture.keys".into());
        dialog.receive(SetupUpdate::Finished(Ok(result)));
        assert_eq!(
            dialog.view().message,
            "Setup complete for 00:00:00:00:00:07."
        );
        assert!(dialog.view().detail.contains("Step on the scale"));

        dialog.receive(SetupUpdate::Finished(Err(io::Error::other(
            "fixture network error",
        ))));
        dialog.receive(SetupUpdate::Step(RegistrationStep::ScaleDiscovery));
        let view = dialog.view();
        assert!(view.finished && view.failed);
        assert_eq!(view.detail, "fixture network error");
    }
}
