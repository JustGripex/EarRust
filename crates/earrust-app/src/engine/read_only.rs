//! Looks, but does not touch: a backend that drops every change. For trying
//! things out against the real devices (`--read-only`).

use earrust_core::{DevicePeak, Snapshot};

use super::bridge::{Backend, Command, Failure};

pub struct ReadOnly<B>(pub B);

impl<B: Backend> Backend for ReadOnly<B> {
    fn snapshot(&mut self) -> Result<Snapshot, Failure> {
        self.0.snapshot()
    }

    fn peaks(&mut self, device: &str) -> Result<DevicePeak, Failure> {
        self.0.peaks(device)
    }

    /// Never reaches the wrapped backend. The UI finds out with the next
    /// snapshot that nothing has changed.
    fn execute(&mut self, command: &Command) -> Result<(), Failure> {
        if cfg!(debug_assertions) {
            eprintln!("earrust: read-only, dropped {command:?}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use earrust_core::Flow;

    use super::*;

    /// Answers questions and panics on any change.
    struct Untouchable;

    impl Backend for Untouchable {
        fn snapshot(&mut self) -> Result<Snapshot, Failure> {
            Ok(Snapshot::default())
        }

        fn peaks(&mut self, device: &str) -> Result<DevicePeak, Failure> {
            Ok(DevicePeak {
                device_id: device.into(),
                left: 0.5,
                right: 0.5,
                apps: Vec::new(),
            })
        }

        fn execute(&mut self, command: &Command) -> Result<(), Failure> {
            panic!("{command:?} got through");
        }
    }

    #[test]
    fn reads_pass_and_changes_do_not() {
        let mut backend = ReadOnly(Untouchable);
        let device = || "d".to_owned();
        let app = || "a".to_owned();
        let flow = Flow::Input;
        for command in [
            Command::SetDeviceVolume {
                device: device(),
                volume: 1.0,
            },
            Command::SetDeviceMute {
                device: device(),
                muted: false,
            },
            Command::SetAppVolume {
                device: device(),
                app: app(),
                volume: 1.0,
            },
            Command::SetAppMute {
                device: device(),
                app: app(),
                muted: false,
            },
            Command::SetDefaultDevice {
                flow,
                device: device(),
            },
            Command::SetCommunicationsDevice {
                flow,
                device: device(),
            },
        ] {
            assert_eq!(backend.execute(&command), Ok(()));
        }
        assert_eq!(backend.snapshot(), Ok(Snapshot::default()));
        assert_eq!(backend.peaks("d").map(|p| p.left), Ok(0.5));
    }
}
