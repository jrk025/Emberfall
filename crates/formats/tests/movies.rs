//! Plays every movie in the owner's `DIABDAT.MPQ` from its first frame to the
//! last. Skipped (with a message) when `assets/DIABDAT.MPQ` isn't there.

use std::time::Duration;

use d1_formats::Movie;

/// Each movie's number of frames and the seconds it takes.
const MOVIES: [(&str, usize, f32); 9] = [
    ("logo", 240, 16.0),
    ("diablo1", 1603, 106.9),
    ("fprst3", 240, 15.8),
    ("diabvic1", 1118, 74.5),
    ("diabvic2", 1118, 74.5),
    ("diabvic3", 1118, 74.5),
    ("diabend", 825, 55.0),
    ("loopdend", 81, 5.4),
    ("doom", 152, 12.9),
];

#[test]
fn every_movie_plays_to_its_end() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
    let found = std::fs::read_dir(folder).ok().and_then(|files| {
        files
            .flatten()
            .find(|f| f.file_name().eq_ignore_ascii_case("diabdat.mpq"))
    });
    let Some(file) = found else {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
        return;
    };
    let mut archive = d1_mpq::Archive::open(file.path()).unwrap();
    for (name, frames, seconds) in MOVIES {
        let bytes = archive.read_file(&format!("gendata\\{name}.smk")).unwrap();
        let mut movie = Movie::parse(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(movie.frame_count(), frames, "{name}");
        assert_eq!((movie.picture().width, movie.picture().height), (320, 156));
        let length = movie.frame_time() * frames as u32;
        let close = |a: Duration, b: f32, by: f32| (a.as_secs_f32() - b).abs() < by;
        assert!(close(length, seconds, 0.1), "{name}: {length:?}");

        let mut colorful = 0;
        while movie.next_frame().unwrap_or_else(|e| panic!("{name}: {e}")) {
            let colors = &movie.palette().colors;
            let bright = |p: &&Option<u8>| colors[usize::from(p.unwrap())].iter().any(|&c| c > 40);
            colorful += usize::from(movie.picture().pixels.iter().filter(bright).count() > 1000);
        }
        assert_eq!(movie.position(), frames, "{name}");
        assert!(colorful > frames / 2, "{name}: {colorful} bright frames");

        // The sound is as long as the picture.
        let sound = movie.sound().unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(sound.is_none(), ["loopdend", "doom"].contains(&name));
        if let Some(wav) = sound {
            let per_second = f64::from(wav.sample_rate) * f64::from(wav.channels);
            let sounds = Duration::from_secs_f64(wav.samples.len() as f64 / per_second);
            assert!(
                close(sounds, seconds, 1.5),
                "{name}: {sounds:?} of {length:?}"
            );
            let loudest = wav.samples.iter().fold(0.0, |a: f32, s| a.max(s.abs()));
            assert!(loudest > 0.2, "{name}: {loudest}");
            // Sounds are smooth: from one sample to the next they change less
            // than they swing. In noise it is the other way round.
            let swing: f32 = wav.samples.iter().map(|s| s.abs()).sum();
            let steps = wav.samples.windows(2).map(|s| (s[1] - s[0]).abs());
            let roughness = steps.sum::<f32>() / swing;
            assert!(roughness < 0.5, "{name}: {roughness}");
        }
    }
}
