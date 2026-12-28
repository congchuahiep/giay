//! Measured paragraph geometry: visual lines, caret targets, and pointer hits.

mod caret;
mod hit;
mod line;

pub(crate) use caret::{GoalColumn, Neighbour, horizontal_target, vertical_target};
pub(crate) use hit::{
    caret_offset_in_paragraph, nearest_caret_offset_in_paragraph, paragraph_line_areas,
};
pub(crate) use line::caret_line;
