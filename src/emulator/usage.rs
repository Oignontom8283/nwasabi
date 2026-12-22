//! What the application uses of memory: heap and stack.

/// An address range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

/// Memory usage by the application since it was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    /// Range reserved for the heap, current program limit (`brk`) and highest address written.
    pub heap: Span,
    pub heap_break: u32,
    pub heap_high_water: Option<u32>,
    /// Range reserved for the stack (the stack grows down from `end`) and lowest address written.
    pub stack: Span,
    pub stack_low_water: Option<u32>,
    /// Pile actuelle.
    pub sp: u32,
}
