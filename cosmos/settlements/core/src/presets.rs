//! The plain things that come with Cosmos. A project has its own beside them.

/// Where a preset is in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Pads,
    Homes,
    Trade,
    Industry,
    Defence,
    Spots,
}

/// One line of the list. Its key is in files and never changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub key: &'static str,
    pub group: Group,
    /// Width, depth and height in metres.
    pub size: [f64; 3],
}

impl Preset {
    #[rustfmt::skip]
    pub const ALL: &[Self] = &[
        Self::new("pad_small", Group::Pads, [20.0, 20.0, 0.5]),
        Self::new("pad_medium", Group::Pads, [40.0, 40.0, 0.5]),
        Self::new("pad_large", Group::Pads, [90.0, 90.0, 0.8]),
        Self::new("house", Group::Homes, [12.0, 10.0, 6.0]),
        Self::new("block", Group::Homes, [24.0, 14.0, 18.0]),
        Self::new("dome", Group::Homes, [30.0, 30.0, 15.0]),
        Self::new("shop", Group::Trade, [16.0, 14.0, 8.0]),
        Self::new("office", Group::Trade, [18.0, 18.0, 28.0]),
        Self::new("hangar", Group::Industry, [40.0, 60.0, 16.0]),
        Self::new("store", Group::Industry, [20.0, 30.0, 8.0]),
        Self::new("tank", Group::Industry, [12.0, 12.0, 10.0]),
        Self::new("mast", Group::Industry, [4.0, 4.0, 40.0]),
        Self::new("wall", Group::Defence, [20.0, 2.0, 6.0]),
        Self::new("barracks", Group::Defence, [18.0, 12.0, 7.0]),
        Self::new("tower", Group::Defence, [8.0, 8.0, 20.0]),
        Self::new("spot_player", Group::Spots, [1.0, 1.0, 2.0]),
        Self::new("spot_vehicle", Group::Spots, [4.0, 6.0, 3.0]),
    ];

    const fn new(key: &'static str, group: Group, size: [f64; 3]) -> Self {
        Self { key, group, size }
    }
}

/// `None` for one of the project's own.
pub fn find(key: &str) -> Option<&'static Preset> {
    Preset::ALL.iter().find(|preset| preset.key == key)
}
