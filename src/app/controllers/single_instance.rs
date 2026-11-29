//! The running instance's side of T0134, switched at run time (T0135).
//!
//! "Open files in the running window" takes effect when Settings is saved,
//! in both directions: switched off, the listener stops and its socket is
//! removed; switched on, it starts again, with the same private-directory
//! and stale-socket checks as at startup.

use std::path::PathBuf;

use crate::app::services::single_instance::{self, Listener, OpenRequest, Server};

/// What the listener does with a request; a new one for each start.
pub type Handler = Box<dyn FnMut(OpenRequest) -> bool + Send + 'static>;

/// The endpoint this instance may listen on, and its listener when it does.
pub struct SingleInstanceController {
    endpoint: Option<PathBuf>,
    make_handler: Box<dyn Fn() -> Handler>,
    /// Bound at startup, before the state existed, and not serving yet:
    /// connections made in between wait in its backlog.
    bound: Option<Listener>,
    server: Option<Server>,
}

impl SingleInstanceController {
    /// `endpoint`: the socket of this instance's startup session, or `None`
    /// when there is no private place for one (then it never listens).
    pub fn new(endpoint: Option<PathBuf>, make_handler: impl Fn() -> Handler + 'static) -> Self {
        Self::new_with(endpoint, None, make_handler)
    }

    /// [`Self::new`], adopting a listener bound early at startup (before
    /// FLTK started), so the first `set_listening(true)` only starts
    /// serving it.
    pub fn new_with(
        endpoint: Option<PathBuf>,
        bound: Option<Listener>,
        make_handler: impl Fn() -> Handler + 'static,
    ) -> Self {
        Self {
            endpoint,
            make_handler: Box::new(make_handler),
            bound,
            server: None,
        }
    }

    /// Whether this instance serves later launches now.
    pub fn is_listening(&self) -> bool {
        self.server.is_some()
    }

    /// Listen for later launches, or stop, as `wanted` says. Starting
    /// checks the private directory again and replaces a stale socket; a
    /// live instance on the endpoint keeps it, and then this one does not
    /// listen.
    pub fn set_listening(&mut self, wanted: bool) {
        match (wanted, self.server.take()) {
            (true, Some(server)) => self.server = Some(server),
            (true, None) => self.server = self.start(),
            (false, Some(server)) => server.stop(),
            (false, None) => {
                // Bound early but never served: let it go, socket and all.
                if let Some(bound) = self.bound.take() {
                    let (path, identity) = bound.path_and_identity();
                    drop(bound);
                    single_instance::remove_endpoint(&path, identity);
                }
            }
        }
    }

    fn start(&mut self) -> Option<Server> {
        if let Some(bound) = self.bound.take() {
            return Some(bound.serve((self.make_handler)()));
        }
        let path = self.endpoint.as_ref()?;
        if let Err(e) = single_instance::ensure_private_dir(path.parent()?) {
            eprintln!("[single-instance] {e}");
            return None;
        }
        let listener = single_instance::listen(path).ok()?;
        Some(listener.serve((self.make_handler)()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::services::single_instance::{Forward, encode, endpoint_in, forward};

    #[test]
    fn single_instance_controller_follows_the_setting() {
        let tmp = tempfile::tempdir().unwrap();
        let path = endpoint_in(&tmp.path().join("ferrispad"), None).unwrap();
        let files = vec!["a.txt".to_string()];
        let message = encode(std::path::Path::new("/w"), &files, None, false, None).unwrap();
        let mut controller =
            SingleInstanceController::new(Some(path.clone()), || Box::new(|_: OpenRequest| true));

        assert!(!controller.is_listening());
        assert_eq!(forward(&path, &message), Forward::NoServer);

        controller.set_listening(true);
        assert!(controller.is_listening() && path.exists());
        assert_eq!(forward(&path, &message), Forward::Sent);
        controller.set_listening(true);
        assert_eq!(
            forward(&path, &message),
            Forward::Sent,
            "on twice: still one"
        );

        controller.set_listening(false);
        assert!(!controller.is_listening() && !path.exists());
        assert_eq!(forward(&path, &message), Forward::NoServer);

        controller.set_listening(true);
        assert_eq!(forward(&path, &message), Forward::Sent, "back on");
        controller.set_listening(false);
    }

    /// A listener bound before the controller exists is adopted: a launch
    /// that connects in between waits in the backlog and is served once,
    /// when serving starts.
    #[test]
    fn single_instance_controller_adopts_a_listener_bound_early() {
        use std::sync::{Arc, Mutex};
        let tmp = tempfile::tempdir().unwrap();
        let path = endpoint_in(&tmp.path().join("ferrispad"), None).unwrap();
        let early = single_instance::listen(&path).unwrap();

        let files = vec!["a.txt".to_string()];
        let message = encode(std::path::Path::new("/w"), &files, None, false, None).unwrap();
        let (launch_path, launch_message) = (path.clone(), message.clone());
        let launch = std::thread::spawn(move || forward(&launch_path, &launch_message));
        std::thread::sleep(std::time::Duration::from_millis(200));

        let served = Arc::new(Mutex::new(0));
        let counter = served.clone();
        let mut controller =
            SingleInstanceController::new_with(Some(path.clone()), Some(early), move || {
                let counter = counter.clone();
                Box::new(move |_: OpenRequest| {
                    *counter.lock().unwrap() += 1;
                    true
                })
            });
        controller.set_listening(true);
        assert_eq!(launch.join().unwrap(), Forward::Sent, "the early launch");
        assert_eq!(*served.lock().unwrap(), 1, "served once");
        controller.set_listening(false);
        assert!(!path.exists());
    }

    /// Bound early, then the setting is off before serving: the socket goes.
    #[test]
    fn single_instance_controller_drops_an_unserved_listener() {
        let tmp = tempfile::tempdir().unwrap();
        let path = endpoint_in(&tmp.path().join("ferrispad"), None).unwrap();
        let early = single_instance::listen(&path).unwrap();
        let mut controller =
            SingleInstanceController::new_with(Some(path.clone()), Some(early), || {
                Box::new(|_: OpenRequest| true)
            });
        controller.set_listening(false);
        assert!(!path.exists());
    }

    #[test]
    fn single_instance_controller_without_endpoint_never_listens() {
        let mut controller =
            SingleInstanceController::new(None, || Box::new(|_: OpenRequest| true));
        controller.set_listening(true);
        assert!(!controller.is_listening());
    }
}
