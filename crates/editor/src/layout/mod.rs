//! Measured paragraph geometry: visual lines, caret targets, and pointer hits.

mod caret;
mod hit;
mod line;

pub(crate) use caret::{GoalColumn, Neighbour, horizontal_target, vertical_target};
pub(crate) use hit::{hit_test, hit_test_nearest};
pub(crate) use line::caret_line;
