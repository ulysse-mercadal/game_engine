//! Finds a machine without making the game wait.

use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;

/// Something that another thread looks for, from the address that the user wrote.
pub struct Search<T> {
    /// `None` once it is over.
    answer: Mutex<Option<Receiver<Option<T>>>>,
}

pub enum Found<T> {
    NotYet,
    /// Also once it was given.
    Nothing,
    This(T),
}

impl<T: Send + 'static> Search<T> {
    /// Starts to search on another thread.
    ///
    /// # Arguments
    ///
    /// * `address` - The address, as the user wrote it.
    /// * `find` - Finds what is at an address. `None` if there is nothing.
    ///
    /// # Panics
    ///
    /// Panics if the system cannot start a thread.
    pub fn new(address: &str, find: fn(&str) -> Option<T>) -> Self {
        let address = address.to_owned();
        let (sender, answer) = channel();
        thread::spawn(move || _ = sender.send(find(&address)));
        Self {
            answer: Mutex::new(Some(answer)),
        }
    }

    /// What was found. It is only given once.
    pub fn poll(&mut self) -> Found<T> {
        let answer = self.answer.get_mut();
        let answer = answer.unwrap_or_else(PoisonError::into_inner);
        let result = answer.as_ref().map(Receiver::try_recv);
        if matches!(result, Some(Err(TryRecvError::Empty))) {
            return Found::NotYet;
        }
        *answer = None;
        match result {
            Some(Ok(Some(found))) => Found::This(found),
            _ => Found::Nothing,
        }
    }
}

/// The addresses that a name means, since a machine can have several and only listen to
/// one. `None` if the name is not found, or if the port is missing. It can block.
///
/// # Arguments
///
/// * `address` - The address, with its port.
pub fn resolve(address: &str) -> Option<Vec<SocketAddr>> {
    Some(address.to_socket_addrs().ok()?.collect())
}
