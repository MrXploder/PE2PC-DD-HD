#[path = "../crates/pe2-host/src/runtime/cdrom.rs"]
pub mod cdrom;
#[path = "../crates/pe2-host/src/runtime/spu/xa.rs"]
pub mod xa;

use crate::{calls::call_psx, irq, memory};

unsafe extern "C" {
    fn pc_scan_images() -> i32;
}

pub fn scan_images() {
    assert!(unsafe { pc_scan_images() } >= 0);
}

pub fn trace(_: &str) -> bool {
    false
}

pub mod mods {
    pub mod files {
        use std::collections::HashMap;
        use std::sync::Arc;

        pub type Overrides = HashMap<u32, Arc<Vec<u8>>>;
        pub type Starts = HashMap<u32, String>;

        pub fn overrides(_: &mut dyn crate::disc::Disc, _: usize) -> (Overrides, Starts) {
            Default::default()
        }
    }

    pub fn file_read(_: usize, _: &str) {
        unreachable!()
    }

    pub mod movies {
        pub fn mutes_xa() -> bool {
            unreachable!()
        }
    }
}

mod spu {
    pub use super::xa;
    pub fn clear_cd_audio() {}
    pub fn stamp() -> f64 {
        unreachable!()
    }
    pub fn push_cd_audio(_: Vec<(i16, i16)>) {
        unreachable!()
    }
}

mod stream {
    pub fn active() -> bool {
        unreachable!()
    }
    pub fn set_active(_: bool) {
        unreachable!()
    }
    pub fn push_sector(_: &[u8], _: [u8; 3], _: (usize, u32)) {
        unreachable!()
    }
}
