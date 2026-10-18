//! The CPU f64 oracle: the precision authority of the validation ladder.
//!
//! Exposed as a pure tile function (scene revision, camera, tile in; pixels
//! and diagnostics out) with no threading inside the crate: the `cli` drives
//! it with rayon and `web` drives one instance per worker.
