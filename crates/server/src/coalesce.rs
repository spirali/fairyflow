//! Pointer moves queued faster than the editor handles them (feature 024, FR-007). Only the
//! latest position matters, since frames are throttled by the browser's acknowledgements; every
//! other event is kept, in order.

/// Starting from `first`, takes events from `next` while `is_move` holds for them, keeping only
/// the last. Returns the move to handle and the first event that is not a move, if one was taken.
pub fn latest_move<E>(
    first: E,
    mut next: impl FnMut() -> Option<E>,
    is_move: impl Fn(&E) -> bool,
) -> (E, Option<E>) {
    let mut latest = first;
    while let Some(event) = next() {
        if is_move(&event) {
            latest = event;
        } else {
            return (latest, Some(event));
        }
    }
    (latest, None)
}

#[cfg(test)]
mod tests {
    use super::latest_move;

    #[derive(Debug, PartialEq)]
    enum E {
        Move(u32),
        Up(u32),
    }

    #[test]
    fn keeps_the_last_of_many_moves_and_stops_at_the_release() {
        let mut queue = (2..=50).map(E::Move).chain([E::Up(50), E::Move(99)]);
        let (latest, after) = latest_move(E::Move(1), || queue.next(), |e| matches!(e, E::Move(_)));
        assert_eq!(latest, E::Move(50));
        assert_eq!(after, Some(E::Up(50)));
        assert_eq!(
            queue.next(),
            Some(E::Move(99)),
            "nothing after the release is taken"
        );
    }

    #[test]
    fn a_lone_move_is_kept() {
        let (latest, after) = latest_move(E::Move(1), || None, |e| matches!(e, E::Move(_)));
        assert_eq!((latest, after), (E::Move(1), None));
    }
}
