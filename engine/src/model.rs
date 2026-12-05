use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Other,
    Image,
    Audio,
    Video,
}

impl Kind {
    pub fn code(self) -> i64 {
        match self {
            Kind::Other => 0,
            Kind::Image => 1,
            Kind::Audio => 2,
            Kind::Video => 3,
        }
    }

    pub fn from_code(c: i64) -> Kind {
        match c {
            1 => Kind::Image,
            2 => Kind::Audio,
            3 => Kind::Video,
            _ => Kind::Other,
        }
    }

    pub fn from_path(p: &Path) -> Kind {
        let e = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        match e.as_str() {
            "jpg" | "jpeg" | "jpe" | "jfif" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "heif"
            | "avif" => Kind::Image,
            "mp3" | "m4a" | "aac" | "flac" | "ogg" | "oga" | "opus" | "wav" | "wma" | "aiff" | "aif" | "ape" | "wv"
            | "mka" | "amr" | "3ga" | "m4b" | "mp2" | "ac3" => Kind::Audio,
            "mp4" | "m4v" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "flv" | "3gp" | "mpg" | "mpeg" | "ts" | "mts"
            | "m2ts" | "vob" | "ogv" | "divx" | "asf" => Kind::Video,
            _ => Kind::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Level {
    Basic,
    Normal,
    Full,
}

impl Level {
    pub fn code(self) -> i64 {
        match self {
            Level::Basic => 1,
            Level::Normal => 2,
            Level::Full => 3,
        }
    }

    pub fn from_code(c: i64) -> Level {
        match c {
            1 => Level::Basic,
            3 => Level::Full,
            _ => Level::Normal,
        }
    }

    pub fn video_step(self) -> f64 {
        match self {
            Level::Basic => 5.0,
            _ => 1.0,
        }
    }

    pub fn video_sig_level(self) -> i64 {
        match self {
            Level::Basic => 1,
            _ => 2,
        }
    }

    pub fn embeddings(self) -> bool {
        self == Level::Full
    }

    pub fn audio_masks(self) -> usize {
        match self {
            Level::Full => 4,
            _ => 3,
        }
    }

    pub fn resample_search(self) -> bool {
        self == Level::Full
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Rel {
    Identical,
    SameImage,
    SimilarImage,
    SameAudio,
    ContainedAudio,
    PartialAudio,
    SameVideo,
    ContainedVideo,
    PartialVideo,
    Jingle,
    CroppedImage,
}

impl Rel {
    pub fn code(self) -> i64 {
        match self {
            Rel::Identical => 1,
            Rel::SameImage => 2,
            Rel::SimilarImage => 3,
            Rel::SameAudio => 4,
            Rel::ContainedAudio => 5,
            Rel::PartialAudio => 6,
            Rel::SameVideo => 7,
            Rel::ContainedVideo => 8,
            Rel::PartialVideo => 9,
            Rel::Jingle => 10,
            Rel::CroppedImage => 11,
        }
    }

    pub fn from_code(c: i64) -> Option<Rel> {
        Some(match c {
            1 => Rel::Identical,
            2 => Rel::SameImage,
            3 => Rel::SimilarImage,
            4 => Rel::SameAudio,
            5 => Rel::ContainedAudio,
            6 => Rel::PartialAudio,
            7 => Rel::SameVideo,
            8 => Rel::ContainedVideo,
            9 => Rel::PartialVideo,
            10 => Rel::Jingle,
            11 => Rel::CroppedImage,
            _ => return None,
        })
    }

    pub fn strong(self) -> bool {
        matches!(self, Rel::Identical | Rel::SameImage | Rel::SameAudio | Rel::SameVideo)
    }

    pub fn visible(self) -> bool {
        self != Rel::Jingle
    }

    pub fn name(self) -> &'static str {
        match self {
            Rel::Identical => "identical",
            Rel::SameImage => "same_image",
            Rel::SimilarImage => "similar_image",
            Rel::SameAudio => "same_audio",
            Rel::ContainedAudio => "contained_audio",
            Rel::PartialAudio => "partial_audio",
            Rel::SameVideo => "same_video",
            Rel::ContainedVideo => "contained_video",
            Rel::PartialVideo => "partial_video",
            Rel::Jingle => "jingle",
            Rel::CroppedImage => "cropped_image",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MatchDetail {
    pub a_start: f64,
    pub b_start: f64,
    pub len: f64,
    pub speed: f64,
    pub err: f64,
    pub cov_a: f64,
    pub cov_b: f64,
    pub orient: u8,
    pub dist: u32,
}

pub const FAMILY_IMAGE: i64 = 1;
pub const FAMILY_AUDIO: i64 = 2;
pub const FAMILY_VIDEO: i64 = 3;
pub const FAMILY_EMBED: i64 = 4;
