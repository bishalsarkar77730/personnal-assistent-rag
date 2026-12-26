use std::path::{Path, PathBuf};

use crate::config::SpeechModel;
use crate::download::{Bundle, RemoteFile};
use crate::voice::owner::Check;
use crate::voice::whisper::Ears;

pub const EMBEDDER_ID: &str = "minilm-l12-multilingual-int8";

macro_rules! minilm {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/Xenova/paraphrase-multilingual-MiniLM-L12-v2/resolve/2c4055b12046f11709e9df2c122e59ffbdc2f900/",
            $file
        )
    };
}

macro_rules! ggml {
    ($file:literal) => {
        concat!("https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/", $file)
    };
}

macro_rules! supertonic {
    ($file:literal) => {
        concat!("https://huggingface.co/Supertone/supertonic-3/resolve/3cadd1ee6394adea1bd021217a0e650ede09a323/", $file)
    };
}

pub static SEARCH: Bundle = Bundle {
    name: "search",
    dir: "search",
    files: &[
        RemoteFile {
            path: "model.onnx",
            url: minilm!("onnx/model_quantized.onnx"),
            size: 118_308_126,
            sha256: "66fc00f5f29afcaff34092e1bdd20008ca3918265a82fb9695a551e510cc4ebc",
        },
        RemoteFile {
            path: "tokenizer.json",
            url: minilm!("tokenizer.json"),
            size: 17_082_913,
            sha256: "b60b6b43406a48bf3638526314f3d232d97058bc93472ff2de930d43686fa441",
        },
        RemoteFile {
            path: "config.json",
            url: minilm!("config.json"),
            size: 673,
            sha256: "05b570bff786faa5c4604152aa16f19f77ed6dfc31e47dd0f3dd987078693ac7",
        },
        RemoteFile {
            path: "special_tokens_map.json",
            url: minilm!("special_tokens_map.json"),
            size: 280,
            sha256: "06e405a36dfe4b9604f484f6a1e619af1a7f7d09e34a8555eb0b77b66318067f",
        },
        RemoteFile {
            path: "tokenizer_config.json",
            url: minilm!("tokenizer_config.json"),
            size: 496,
            sha256: "3f5961b9ac86288cccdb97f32fb848d6187c78e1603958c53f3ea1f296b7d8a2",
        },
    ],
};

static VOICE_BASE: Bundle = Bundle {
    name: "voice",
    dir: "voice",
    files: &[RemoteFile {
        path: "ggml-base-q5_1.bin",
        url: ggml!("ggml-base-q5_1.bin"),
        size: 59_707_625,
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
    }],
};

static VOICE_LARGE: Bundle = Bundle {
    name: "voice",
    dir: "voice",
    files: &[
        RemoteFile {
            path: "ggml-apex-hinglish-q5_0.bin",
            url: "https://huggingface.co/Marquestra/Whisper-Hindi2Hinglish-Apex-GGML/resolve/d1de3ff618856e5675c47d3158ca820506fb4d9e/ggml-apex-hinglish-q5_0.bin",
            size: 574_041_195,
            sha256: "9d877151b15cec1feb9110cfbc0a3162cf377bcc0ab1935174226f461cf60f13",
        },
        RemoteFile {
            path: "ggml-base-q5_1.bin",
            url: ggml!("ggml-base-q5_1.bin"),
            size: 59_707_625,
            sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        },
    ],
};

pub static SPEECH: Bundle = Bundle {
    name: "speech",
    dir: "speech",
    files: &[
        RemoteFile {
            path: "duration_predictor.onnx",
            url: supertonic!("onnx/duration_predictor.onnx"),
            size: 3_700_147,
            sha256: "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db",
        },
        RemoteFile {
            path: "text_encoder.onnx",
            url: supertonic!("onnx/text_encoder.onnx"),
            size: 36_416_150,
            sha256: "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff",
        },
        RemoteFile {
            path: "vector_estimator.onnx",
            url: supertonic!("onnx/vector_estimator.onnx"),
            size: 256_534_781,
            sha256: "883ac868ea0275ef0e991524dc64f16b3c0376efd7c320af6b53f5b780d7c61c",
        },
        RemoteFile {
            path: "vocoder.onnx",
            url: supertonic!("onnx/vocoder.onnx"),
            size: 101_424_195,
            sha256: "085de76dd8e8d5836d6ca66826601f615939218f90e519f70ee8a36ed2a4c4ba",
        },
        RemoteFile {
            path: "tts.json",
            url: supertonic!("onnx/tts.json"),
            size: 8_253,
            sha256: "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09",
        },
        RemoteFile {
            path: "unicode_indexer.json",
            url: supertonic!("onnx/unicode_indexer.json"),
            size: 277_676,
            sha256: "9bf7346e43883a81f8645c81224f786d43c5b57f3641f6e7671a7d6c493cb24f",
        },
        RemoteFile {
            path: "F1.json",
            url: supertonic!("voice_styles/F1.json"),
            size: 292_046,
            sha256: "bbdec6ee00231c2c742ad05483df5334cab3b52fda3ba38e6a07059c4563dbc2",
        },
        RemoteFile {
            path: "M1.json",
            url: supertonic!("voice_styles/M1.json"),
            size: 291_748,
            sha256: "e35604687f5d23694b8e91593a93eec0e4eca6c0b02bb8ed69139ab2ea6b0a5b",
        },
    ],
};

static VOICE_SMALL: Bundle = Bundle {
    name: "voice",
    dir: "voice",
    files: &[RemoteFile {
        path: "ggml-small-q5_1.bin",
        url: ggml!("ggml-small-q5_1.bin"),
        size: 190_085_487,
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    }],
};

pub const OWNER_ID: &str = "campplus-voxceleb-16k";

pub static OWNER: Bundle = Bundle {
    name: "owner",
    dir: "owner",
    files: &[RemoteFile {
        path: "voice.onnx",
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx",
        size: 29_596_979,
        sha256: "98daf9bcf1c8abf3db374fec4c27a5eda7c58705bb3f180d057b085a72a88bb5",
    }],
};

pub fn owner(models: &Path, print: PathBuf, enforce: bool) -> Check {
    let model = OWNER.installed(models).then(|| OWNER.dir(models).join(OWNER.files[0].path));
    Check { id: OWNER_ID, model, print, enforce }
}

pub fn ears(model: SpeechModel, models: &Path) -> Ears {
    let bundle = voice(model);
    let at = |n: usize| bundle.files.get(n).map(|f| bundle.dir(models).join(f.path));
    Ears { model: at(0).unwrap_or_default(), gpu: model == SpeechModel::Large, wake: at(1) }
}

pub fn usable_voice(chosen: SpeechModel, models: &Path) -> Option<SpeechModel> {
    [chosen, SpeechModel::Small, SpeechModel::Base].into_iter().find(|model| voice(*model).installed(models))
}

pub fn voice(model: SpeechModel) -> &'static Bundle {
    match model {
        SpeechModel::Base => &VOICE_BASE,
        SpeechModel::Small => &VOICE_SMALL,
        SpeechModel::Large => &VOICE_LARGE,
    }
}
