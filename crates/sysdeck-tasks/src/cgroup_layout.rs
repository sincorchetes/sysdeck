//! Which columns of the cgroup tree are shown, for the width the terminal has.
//!
//! The tree has ten cells in a row: the name and nine numbers. On a wide terminal they all
//! fit; on a narrow one the name would be squeezed to nothing, so the columns that matter
//! least go first: the network, then the trend. A cell is named by its position in the
//! full row, whichever are shown.

/// How many cells a full row has.
pub const CELLS: usize = 10;

pub const NAME: usize = 0;
pub const CPU: usize = 1;
pub const TREND: usize = 2;
pub const MEMORY: usize = 3;
pub const LIMIT: usize = 4;
pub const TASKS: usize = 5;
pub const IO_READ: usize = 6;
pub const IO_WRITE: usize = 7;
pub const NET_IN: usize = 8;
pub const NET_OUT: usize = 9;

/// Bars in the trend, and readings to each: at one every three seconds, sixteen bars of
/// ten readings show the last eight minutes.
pub const TREND_WIDTH: usize = 16;

/// Widths of cells 1 to 9. A rate such as `123.4 MiB/s` takes eleven.
const WIDTHS: [usize; CELLS - 1] = [7, TREND_WIDTH, 10, 10, 6, 11, 11, 11, 11];

/// From this width everything is shown.
const FULL_FROM: u16 = 140;
/// From this width everything but the network is.
const NO_NET_FROM: u16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Every column.
    Full,
    /// Without the network.
    NoNet,
    /// Without the network and the trend.
    Compact,
}

impl Layout {
    pub fn for_width(total: u16) -> Layout {
        match total {
            w if w >= FULL_FROM => Layout::Full,
            w if w >= NO_NET_FROM => Layout::NoNet,
            _ => Layout::Compact,
        }
    }

    /// The cells shown after the name, by their position in the full row.
    pub fn columns(self) -> &'static [usize] {
        match self {
            Layout::Full => &[
                CPU, TREND, MEMORY, LIMIT, TASKS, IO_READ, IO_WRITE, NET_IN, NET_OUT,
            ],
            Layout::NoNet => &[CPU, TREND, MEMORY, LIMIT, TASKS, IO_READ, IO_WRITE],
            Layout::Compact => &[CPU, MEMORY, LIMIT, TASKS, IO_READ, IO_WRITE],
        }
    }

    /// The widths of the cells shown after the name.
    pub fn widths(self) -> Vec<usize> {
        self.columns().iter().map(|cell| WIDTHS[cell - 1]).collect()
    }

    /// Width left for the name in a tree `total` columns wide.
    pub fn name_width(self, total: u16) -> usize {
        crate::table::name_width_for(total, &self.widths())
    }

    /// The cells of a full row that this layout shows, the name first.
    pub fn pick(self, row: &[String; CELLS]) -> Vec<String> {
        std::iter::once(NAME)
            .chain(self.columns().iter().copied())
            .map(|cell| row[cell].clone())
            .collect()
    }

    /// The cell that sits at `position` among those shown, the name being 0.
    pub fn cell_at(self, position: usize) -> usize {
        match position {
            0 => NAME,
            at => self.columns()[at - 1],
        }
    }
}

#[cfg(test)]
mod tests;
