//! The speech models this app runs, as published, each pinned to one revision of its repository.
//! An agent's settings come from a server, which can name a model but never say where to get it.
//!
//! To move to a newer revision, take the sizes and `lfs.oid` sums from
//! `https://huggingface.co/api/models/<repository>/tree/<revision>?recursive=true`.

use vizier_core::local_speech::{SpeechFile, SpeechKind, SpeechModel};

const WHISPER: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/";
const KOKORO: &str =
    "https://huggingface.co/hexgrad/Kokoro-82M/resolve/f3ff3571791e39611d31c381e3a41a3af07b4987/";

pub static MODELS: &[SpeechModel] = &[
    whisper("ggml-tiny-q5_1", &[SpeechFile {
        path: "ggml-tiny-q5_1.bin",
        bytes: 32_152_673,
        sha256: "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7",
    }]),
    whisper("ggml-tiny.en-q5_1", &[SpeechFile {
        path: "ggml-tiny.en-q5_1.bin",
        bytes: 32_166_155,
        sha256: "c77c5766f1cef09b6b7d47f21b546cbddd4157886b3b5d6d4f709e91e66c7c2b",
    }]),
    whisper("ggml-tiny-q8_0", &[SpeechFile {
        path: "ggml-tiny-q8_0.bin",
        bytes: 43_537_433,
        sha256: "c2085835d3f50733e2ff6e4b41ae8a2b8d8110461e18821b09a15c40c42d1cca",
    }]),
    whisper("ggml-tiny.en-q8_0", &[SpeechFile {
        path: "ggml-tiny.en-q8_0.bin",
        bytes: 43_550_795,
        sha256: "5bc2b3860aa151a4c6e7bb095e1fcce7cf12c7b020ca08dcec0c6d018bb7dd94",
    }]),
    whisper("ggml-base-q5_1", &[SpeechFile {
        path: "ggml-base-q5_1.bin",
        bytes: 59_707_625,
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
    }]),
    whisper("ggml-base.en-q5_1", &[SpeechFile {
        path: "ggml-base.en-q5_1.bin",
        bytes: 59_721_011,
        sha256: "4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f",
    }]),
    whisper("ggml-tiny", &[SpeechFile {
        path: "ggml-tiny.bin",
        bytes: 77_691_713,
        sha256: "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
    }]),
    whisper("ggml-tiny.en", &[SpeechFile {
        path: "ggml-tiny.en.bin",
        bytes: 77_704_715,
        sha256: "921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f",
    }]),
    whisper("ggml-base-q8_0", &[SpeechFile {
        path: "ggml-base-q8_0.bin",
        bytes: 81_768_585,
        sha256: "c577b9a86e7e048a0b7eada054f4dd79a56bbfa911fbdacf900ac5b567cbb7d9",
    }]),
    whisper("ggml-base.en-q8_0", &[SpeechFile {
        path: "ggml-base.en-q8_0.bin",
        bytes: 81_781_811,
        sha256: "a4d4a0768075e13cfd7e19df3ae2dbc4a68d37d36a7dad45e8410c9a34f8c87e",
    }]),
    whisper("ggml-base", &[SpeechFile {
        path: "ggml-base.bin",
        bytes: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    }]),
    whisper("ggml-base.en", &[SpeechFile {
        path: "ggml-base.en.bin",
        bytes: 147_964_211,
        sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
    }]),
    whisper("ggml-small-q5_1", &[SpeechFile {
        path: "ggml-small-q5_1.bin",
        bytes: 190_085_487,
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    }]),
    whisper("ggml-small.en-q5_1", &[SpeechFile {
        path: "ggml-small.en-q5_1.bin",
        bytes: 190_098_681,
        sha256: "bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30",
    }]),
    whisper("ggml-small-q8_0", &[SpeechFile {
        path: "ggml-small-q8_0.bin",
        bytes: 264_464_607,
        sha256: "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f",
    }]),
    whisper("ggml-small.en-q8_0", &[SpeechFile {
        path: "ggml-small.en-q8_0.bin",
        bytes: 264_477_561,
        sha256: "67a179f608ea6114bd3fdb9060e762b588a3fb3bd00c4387971be4d177958067",
    }]),
    whisper("ggml-small", &[SpeechFile {
        path: "ggml-small.bin",
        bytes: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    }]),
    whisper("ggml-small.en", &[SpeechFile {
        path: "ggml-small.en.bin",
        bytes: 487_614_201,
        sha256: "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d",
    }]),
    whisper("ggml-medium-q5_0", &[SpeechFile {
        path: "ggml-medium-q5_0.bin",
        bytes: 539_212_467,
        sha256: "19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f",
    }]),
    whisper("ggml-medium.en-q5_0", &[SpeechFile {
        path: "ggml-medium.en-q5_0.bin",
        bytes: 539_225_533,
        sha256: "76733e26ad8fe1c7a5bf7531a9d41917b2adc0f20f2e4f5531688a8c6cd88eb0",
    }]),
    whisper("ggml-large-v3-turbo-q5_0", &[SpeechFile {
        path: "ggml-large-v3-turbo-q5_0.bin",
        bytes: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    }]),
    whisper("ggml-medium-q8_0", &[SpeechFile {
        path: "ggml-medium-q8_0.bin",
        bytes: 823_369_779,
        sha256: "42a1ffcbe4167d224232443396968db4d02d4e8e87e213d3ee2e03095dea6502",
    }]),
    whisper("ggml-medium.en-q8_0", &[SpeechFile {
        path: "ggml-medium.en-q8_0.bin",
        bytes: 823_382_461,
        sha256: "43fa2cd084de5a04399a896a9a7a786064e221365c01700cea4666005218f11c",
    }]),
    whisper("ggml-large-v3-turbo-q8_0", &[SpeechFile {
        path: "ggml-large-v3-turbo-q8_0.bin",
        bytes: 874_188_075,
        sha256: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
    }]),
    whisper("ggml-large-v2-q5_0", &[SpeechFile {
        path: "ggml-large-v2-q5_0.bin",
        bytes: 1_080_732_091,
        sha256: "3a214837221e4530dbc1fe8d734f302af393eb30bd0ed046042ebf4baf70f6f2",
    }]),
    whisper("ggml-large-v3-q5_0", &[SpeechFile {
        path: "ggml-large-v3-q5_0.bin",
        bytes: 1_081_140_203,
        sha256: "d75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1",
    }]),
    whisper("ggml-medium", &[SpeechFile {
        path: "ggml-medium.bin",
        bytes: 1_533_763_059,
        sha256: "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
    }]),
    whisper("ggml-medium.en", &[SpeechFile {
        path: "ggml-medium.en.bin",
        bytes: 1_533_774_781,
        sha256: "cc37e93478338ec7700281a7ac30a10128929eb8f427dda2e865faa8f6da4356",
    }]),
    whisper("ggml-large-v3-turbo", &[SpeechFile {
        path: "ggml-large-v3-turbo.bin",
        bytes: 1_624_555_275,
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
    }]),
    whisper("ggml-large-v2-q8_0", &[SpeechFile {
        path: "ggml-large-v2-q8_0.bin",
        bytes: 1_656_129_691,
        sha256: "fef54e6d898246a65c8285bfa83bd1807e27fadf54d5d4e81754c47634737e8c",
    }]),
    whisper("ggml-large-v1", &[SpeechFile {
        path: "ggml-large-v1.bin",
        bytes: 3_094_623_691,
        sha256: "7d99f41a10525d0206bddadd86760181fa920438b6b33237e3118ff6c83bb53d",
    }]),
    whisper("ggml-large-v2", &[SpeechFile {
        path: "ggml-large-v2.bin",
        bytes: 3_094_623_691,
        sha256: "9a423fe4d40c82774b6af34115b8b935f34152246eb19e80e376071d3f999487",
    }]),
    whisper("ggml-large-v3", &[SpeechFile {
        path: "ggml-large-v3.bin",
        bytes: 3_095_033_483,
        sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2",
    }]),
    SpeechModel { kind: SpeechKind::Tts, name: "Kokoro-82M", source: KOKORO, files: KOKORO_FILES, voices: VOICES },
];

const fn whisper(name: &'static str, files: &'static [SpeechFile]) -> SpeechModel {
    SpeechModel { kind: SpeechKind::Stt, name, source: WHISPER, files, voices: &[] }
}

const KOKORO_FILES: &[SpeechFile] = &[
    SpeechFile { path: "config.json", bytes: 2_351, sha256: "5abb01e2403b072bf03d04fde160443e209d7a0dad49a423be15196b9b43c17f" },
    SpeechFile { path: "kokoro-v1_0.pth", bytes: 327_212_226, sha256: "496dba118d1a58f5f3db2efc88dbdc216e0483fc89fe6e47ee1f2c53f18ad1e4" },
];

const VOICES: &[SpeechFile] = &[
    SpeechFile { path: "voices/af_alloy.pt", bytes: 523_425, sha256: "6d877149dd8b348fbad12e5845b7e43d975390e9f3b68a811d1d86168bef5aa3" },
    SpeechFile { path: "voices/af_aoede.pt", bytes: 523_425, sha256: "c03bd1a4c3716c2d8eaa3d50022f62d5c31cfbd6e15933a00b17fefe13841cc4" },
    SpeechFile { path: "voices/af_bella.pt", bytes: 523_425, sha256: "8cb64e02fcc8de0327a8e13817e49c76c945ecf0052ceac97d3081480e8e48d6" },
    SpeechFile { path: "voices/af_heart.pt", bytes: 523_425, sha256: "0ab5709b8ffab19bfd849cd11d98f75b60af7733253ad0d67b12382a102cb4ff" },
    SpeechFile { path: "voices/af_jessica.pt", bytes: 523_435, sha256: "cdfdccb8cc975aa34ee6b89642963b0064237675de0e41a30ae64cc958dd4e87" },
    SpeechFile { path: "voices/af_kore.pt", bytes: 523_420, sha256: "8bfbc512321c3db49dff984ac675fa5ac7eaed5a96cc31104d3a9080e179d69d" },
    SpeechFile { path: "voices/af_nicole.pt", bytes: 523_430, sha256: "c5561808bcf5250fe8c5f5de32caf2d94f27e57e95befdb098c5c85991d4c5da" },
    SpeechFile { path: "voices/af_nova.pt", bytes: 523_420, sha256: "e0233676ddc21908c37a1f102f6b88a59e4e5c1bd764983616eb9eda629dbcd2" },
    SpeechFile { path: "voices/af_river.pt", bytes: 523_425, sha256: "e149459bd9c084416b74756b9bd3418256a8b839088abb07d463730c369dab8f" },
    SpeechFile { path: "voices/af_sarah.pt", bytes: 523_425, sha256: "49bd364ea3be9eb3e9685e8f9a15448c4883112a7c0ff7ab139fa4088b08cef9" },
    SpeechFile { path: "voices/af_sky.pt", bytes: 523_351, sha256: "c799548aed06e0cb0d655a85a01b48e7f10484d71663f9a3045a5b9362e8512c" },
    SpeechFile { path: "voices/am_adam.pt", bytes: 523_420, sha256: "ced7e284aba12472891be1da3ab34db84cc05cc02b5889535796dbf2d8b0cb34" },
    SpeechFile { path: "voices/am_echo.pt", bytes: 523_420, sha256: "8bcfdc852bc985fb45c396c561e571ffb9183930071f962f1b50df5c97b161e8" },
    SpeechFile { path: "voices/am_eric.pt", bytes: 523_420, sha256: "ada66f0eefff34ec921b1d7474d7ac8bec00cd863c170f1c534916e9b8212aae" },
    SpeechFile { path: "voices/am_fenrir.pt", bytes: 523_430, sha256: "98e507eca1db08230ae3b6232d59c10aec9630022d19accac4f5d12fcec3c37a" },
    SpeechFile { path: "voices/am_liam.pt", bytes: 523_420, sha256: "c82550757ddb31308b97f30040dda8c2d609a9e2de6135848d0a948368138518" },
    SpeechFile { path: "voices/am_michael.pt", bytes: 523_435, sha256: "9a443b79a4b22489a5b0ab7c651a0bcd1a30bef675c28333f06971abbd47bd37" },
    SpeechFile { path: "voices/am_onyx.pt", bytes: 523_420, sha256: "e8452be16cd0f6da7b4579eaf7b1e4506e92524882053d86d72b96b9a7fed584" },
    SpeechFile { path: "voices/am_puck.pt", bytes: 523_420, sha256: "dd1d8973f4ce4b7d8ae407c77a435f485dabc052081b80ea75c4f30b84f36223" },
    SpeechFile { path: "voices/am_santa.pt", bytes: 523_425, sha256: "7f2f7582fa2b1f160e90aafe6d0b442a685e773608b6667e545d743b073e97a7" },
    SpeechFile { path: "voices/bf_alice.pt", bytes: 523_425, sha256: "d292651b6af6c0d81705c2580dcb4463fccc0ff7b8d618a471dbb4e45655b3f3" },
    SpeechFile { path: "voices/bf_emma.pt", bytes: 523_420, sha256: "d0a423deabf4a52b4f49318c51742c54e21bb89bbbe9a12141e7758ddb5da701" },
    SpeechFile { path: "voices/bf_isabella.pt", bytes: 523_440, sha256: "cdd4c37003805104d1d08fb1e05855c8fb2c68de24ca6e71f264a30aaa59eefd" },
    SpeechFile { path: "voices/bf_lily.pt", bytes: 523_420, sha256: "6e09c2e481e2d53004d7e5ae7d3a325369e130a6f45c35a6002de75084be9285" },
    SpeechFile { path: "voices/bm_daniel.pt", bytes: 523_430, sha256: "fc3fce4e9c12ed4dbc8fa9680cfe51ee190a96444ce7c3ad647549a30823fc5d" },
    SpeechFile { path: "voices/bm_fable.pt", bytes: 523_425, sha256: "d44935f3135257a9064df99f007fc1342ff1aa767552b4a4fa4c3b2e6e59079c" },
    SpeechFile { path: "voices/bm_george.pt", bytes: 523_430, sha256: "f1bc812213dc59774769e5c80004b13eeb79bd78130b11b2d7f934542dab811b" },
    SpeechFile { path: "voices/bm_lewis.pt", bytes: 523_425, sha256: "b5204750dcba01029d2ac9cec17aec3b20a6d64073c579d694a23cb40effbd0e" },
    SpeechFile { path: "voices/ef_dora.pt", bytes: 523_420, sha256: "d9d69b0f8a2b87a345f269d89639f89dfbd1a6c9da0c498ae36dd34afcf35530" },
    SpeechFile { path: "voices/em_alex.pt", bytes: 523_420, sha256: "5eac53f767c3f31a081918ba531969aea850bed18fe56419b804d642c6973431" },
    SpeechFile { path: "voices/em_santa.pt", bytes: 523_430, sha256: "aa8620cb96cec705823efca0d956a63e158e09ad41aca934d354b7f0778f63cb" },
    SpeechFile { path: "voices/ff_siwis.pt", bytes: 523_425, sha256: "8073bf2d2c4b9543a90f2f0fd2144de4ed157e2d4b79ddeb0d5123066171fbc9" },
    SpeechFile { path: "voices/hf_alpha.pt", bytes: 523_425, sha256: "06906fe05746d13a79c5c01e21fd7233b05027221a933c9ada650f5aafc8f044" },
    SpeechFile { path: "voices/hf_beta.pt", bytes: 523_420, sha256: "63c0a1a6272e98d43f4511bba40e30dd9c8ceaf5f39af869509b9f51a71c503e" },
    SpeechFile { path: "voices/hm_omega.pt", bytes: 523_425, sha256: "b55f02a8e8483fffe0afa566e7d22ed8013acf47ad4f6bbee2795a840155703e" },
    SpeechFile { path: "voices/hm_psi.pt", bytes: 523_351, sha256: "2f0f055cea4f1083f4ef127ece48d71606347f6557dbb961c0ca5740a2da485b" },
    SpeechFile { path: "voices/if_sara.pt", bytes: 523_425, sha256: "6c0b253b955fe32f1a1a86006aebe83d050ea95afd0e7be15182f087deedbf55" },
    SpeechFile { path: "voices/im_nicola.pt", bytes: 523_341, sha256: "234ed06648649f9bd874b37508ea17560b9c993ef85b4ddb3e3a71e062bd2c12" },
    SpeechFile { path: "voices/jf_alpha.pt", bytes: 523_425, sha256: "1bf4c9dc69e45ee46183b071f4db766349aac5592acbcfeaf051018048a5d787" },
    SpeechFile { path: "voices/jf_gongitsune.pt", bytes: 523_351, sha256: "1b171917f18f351e65f2bf9657700cd6bfec4e65589c297525b9cf3c20105770" },
    SpeechFile { path: "voices/jf_nezumi.pt", bytes: 523_420, sha256: "d83f007a7f01783b77014561a7d493d327a0210e143440e91c9b697590d27661" },
    SpeechFile { path: "voices/jf_tebukuro.pt", bytes: 523_435, sha256: "0d6917904438aec85f73a6fa1f7ac2be6481aae47c697834936930a91796c576" },
    SpeechFile { path: "voices/jm_kumo.pt", bytes: 523_425, sha256: "98340afd68b1cee84fe0cd95528cfa6d4b39e416aa75a9df64049d52c8b55896" },
    SpeechFile { path: "voices/pf_dora.pt", bytes: 523_425, sha256: "07e4ff987c5d5a8c3995efd15cc4f0db7c4c15e881b198d8ab7f67ecf51f5eb7" },
    SpeechFile { path: "voices/pm_alex.pt", bytes: 523_425, sha256: "cf0ba8c573c2480fc54123683a35cf1e2ae130428e441eb91f9149bdb188a526" },
    SpeechFile { path: "voices/pm_santa.pt", bytes: 523_430, sha256: "d42103169c5c872abbafb9129133af7e942bb9d272c3cc3b95c203e7d7198c29" },
    SpeechFile { path: "voices/zf_xiaobei.pt", bytes: 523_435, sha256: "9b76be63dab4f4f96962030acc0126a9aee9728608fbbe115e2b58a2bd504df6" },
    SpeechFile { path: "voices/zf_xiaoni.pt", bytes: 523_430, sha256: "95b49f169bf1640f4f43c25e13daa39f7b98d15d00823e83ef5c14b3ced59e49" },
    SpeechFile { path: "voices/zf_xiaoxiao.pt", bytes: 523_440, sha256: "cfaf6f2ded1ee56f1ff94fcd2b0e6cdf32e5b794bdc05b44e7439d44aef5887c" },
    SpeechFile { path: "voices/zf_xiaoyi.pt", bytes: 523_430, sha256: "b5235dbaeef85a4c613bf78af9a88ff63c25bac5f26ba77e36186d8b7ebf05e2" },
    SpeechFile { path: "voices/zm_yunjian.pt", bytes: 523_435, sha256: "76cbf8bad35901d011d9628a2fdceb7b4f1f127e7a3269cb393b3941eb7fc417" },
    SpeechFile { path: "voices/zm_yunxi.pt", bytes: 523_425, sha256: "dbe6e1ce7c3dbaf2f5667432947b638b1c6831ccbe154c4610dbcc44f431e27b" },
    SpeechFile { path: "voices/zm_yunxia.pt", bytes: 523_430, sha256: "bb2b03b08e84d64e1214440ce3b624987fac177f2eeb5bab8571799a3d980acd" },
    SpeechFile { path: "voices/zm_yunyang.pt", bytes: 523_435, sha256: "5238ac22e0c7f8b6cdd2eddd6e444b8a700b73c4674d9a047d59a94ff96379a2" },
];
