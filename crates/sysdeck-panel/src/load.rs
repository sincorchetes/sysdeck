/// State of data that is fetched asynchronously over D-Bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Load<T, E = String> {
    /// Not requested yet (loaded on demand).
    Idle,
    Loading,
    Ready(T),
    Failed(E),
}
