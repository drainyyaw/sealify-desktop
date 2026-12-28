use soundcloud_dl::mp4;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::probe::Hint;
use symphonia::default::get_probe;

const FIXTURE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(FIXTURE_DIR).join(name)).unwrap()
}

fn decode_start(bytes: &[u8], max_packets: usize) -> (usize, u64) {
    let mss = MediaSourceStream::new(
        Box::new(std::io::Cursor::new(bytes.to_vec())),
        Default::default(),
    );
    let mut hint = Hint::new();
    hint.with_extension("m4a");
    let probed = get_probe()
        .format(&hint, mss, &Default::default(), &Default::default())
        .expect("probe failed");
    let mut format = probed.format;
    let track = format.default_track().expect("no default track").clone();

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &Default::default())
        .expect("decoder failed");

    let mut packets = 0usize;
    let mut total_frames: u64 = 0;
    while packets < max_packets {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(error) => panic!("unexpected decoder failure after {packets} packets: {error}"),
        };
        if packet.track_id() != track.id {
            continue;
        }
        let buf = decoder.decode(&packet).expect("decode failed");
        total_frames += buf.frames() as u64;
        packets += 1;
    }
    let sample_rate = track.codec_params.sample_rate.unwrap_or(44100);
    let ms = total_frames * 1000 / sample_rate as u64;
    (packets, ms)
}

#[test]
fn remuxed_m4a_decodes_and_has_duration() {
    let init = fixture("init.mp4");
    let fragments: Vec<_> = (0..22)
        .map(|i| fixture(&format!("data{i:03}.m4s")))
        .collect();

    let mux = mp4::remux(&init, &fragments).expect("remux failed");
    assert!(!mux.bytes.is_empty());
    assert!(mux.duration_ms > 0);
    let mut expected = Vec::new();
    for fragment in &fragments {
        mp4::boxes(fragment, |header, data| {
            if &header.kind == b"mdat" {
                expected.extend_from_slice(data);
            }
            Ok(())
        })
        .unwrap();
    }
    assert!(!expected.is_empty());
    let mut found = false;
    mp4::boxes(&mux.bytes, |header, data| {
        if &header.kind == b"mdat" {
            assert_eq!(data, expected);
            found = true;
        }
        Ok(())
    })
    .unwrap();
    assert!(found);

    let (packets, ms) = decode_start(&mux.bytes, 20);
    assert!(packets > 0, "no decodable packets");
    assert!(ms > 0, "zero duration");

    let (all_packets, all_ms) = decode_start(&mux.bytes, usize::MAX);
    assert_eq!(all_packets, 9212);
    assert!(all_ms.abs_diff(mux.duration_ms) <= 24);
    assert!(all_ms > ms);
    println!("decoded {all_packets} packets, ~{all_ms} ms total");
}
