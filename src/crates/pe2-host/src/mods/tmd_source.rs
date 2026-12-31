pub(super) struct TmdSource {
    pub parts: u32,
    pub counts: u32,
    pub verts: u32,
    pub skeleton: u32,
}

pub(super) fn read(source: u32, word: impl Fn(u32) -> u32) -> TmdSource {
    TmdSource {
        parts: word(source + 0x0C),
        counts: word(source + 0x10),
        verts: word(source + 0x14),
        skeleton: word(source + 0x1C),
    }
}
