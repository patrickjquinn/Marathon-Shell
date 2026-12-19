// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The protocol against byte sequences, played back through `Replay`. The
//! boot ROM sessions are written as `--trace` records them; the agent's are
//! built from mtkclient's exchange and the replies its sources quote.

#![allow(clippy::unwrap_used, reason = "tests")]

use crate::device::{self, Protocol, Splice};
use crate::gpt;
use crate::mtk::brom::{prepare_data, Brom, Identity, TargetConfig};
use crate::mtk::loader::Loader;
use crate::mtk::xml::{self, cmd, create_cmd, get_field, Area, Da, Storage};
use crate::replay::Replay;
use crate::usb::Mode;
use crate::{backup, Error};

const HANDSHAKE: &str = "
    > a0
    < 5f
    > 0a
    < f5
    > 50
    < af
    > 05
    < fa
";

/// An MT6789 preloader: `GET_HW_CODE`, the watchdog stopped, the target
/// config, versions, ME ID and `SoC` ID.
const IDENTIFY: &str = "
    > fd
    < fd
    < 1208 8a00
    # WRITE32 0x10007000 = 0x22000064
    > d4
    < d4
    > 10007000
    < 10007000
    > 00000001
    < 00000001
    < 0001
    > 22000064
    < 22000064
    < 0001
    > d8
    < d8
    < 000000e0 0000
    > fe
    < 03
    > ff
    < 05
    > fc
    < fc
    < 8a00 ca00 0000 0000
    > fe
    < 03
    > e1
    < e1
    < 00000010
    < 00112233445566778899aabbccddeeff
    < 0000
    > fe
    < 03
    > e7
    < e7
    < 00000020
    < 000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f
    < 0000
";

fn mt6789() -> Identity {
    Identity {
        hwcode: 0x1208,
        hw_sub_code: 0x8a00,
        hwver: 0xca00,
        swver: 0,
        target: TargetConfig(0xe0),
        is_brom: false,
        blver: 3,
        bromver: 5,
        meid: Some((0..16).map(|i| i * 0x11).collect()),
        socid: Some((0..32).collect()),
    }
}

#[test]
fn handshake_in_the_boot_rom() {
    let brom = Brom::handshake(Replay::new(HANDSHAKE), Mode::Brom).unwrap();
    brom.pipe.assert_done();
}

#[test]
fn handshake_with_the_preloader_sends_a0_first() {
    let brom =
        Brom::handshake(Replay::new(&format!("> a0\n{HANDSHAKE}")), Mode::Preloader).unwrap();
    brom.pipe.assert_done();
}

#[test]
fn handshake_retries_after_a_wrong_echo() {
    let trace = format!("> a0\n< 00\n# discarded\n< 00\n{HANDSHAKE}");
    let brom = Brom::handshake(Replay::new(&trace), Mode::Brom).unwrap();
    brom.pipe.assert_done();
}

#[test]
fn identifies_an_mt6789_preloader() {
    let mut brom = Brom {
        pipe: Replay::new(IDENTIFY),
    };
    assert_eq!(brom.identify().unwrap(), mt6789());
    brom.pipe.assert_done();
}

#[test]
fn target_config_flags() {
    let t = TargetConfig(0x7);
    assert!(t.sbc() && t.sla() && t.daa());
    assert!(!TargetConfig(0xe0).sbc());
}

#[test]
fn send_da_echoes_its_parameters_and_ends_with_a_zero_length_packet() {
    let da: Vec<u8> = (0u16..1031)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    let padded = prepare_data(&da);
    assert_eq!(padded.len(), 1032);
    let mut t =
        String::from("> d7\n< d7\n> 00200000\n< 00200000\n> 00000408\n< 00000408\n> 00000100\n< 00000100\n< 0000\n");
    for chunk in padded.chunks(512) {
        t += &Replay::line('>', chunk);
    }
    t += ">\n< 1234\n< 0000\n";
    t += "> d5\n< d5\n> 00200000\n< 00200000\n< 0000\n";
    let mut brom = Brom {
        pipe: Replay::new(&t),
    };
    brom.send_da(0x20_0000, &da, 0x100).unwrap();
    brom.jump_da(0x20_0000).unwrap();
    brom.pipe.assert_done();
}

#[test]
fn send_da_stops_where_sla_is_wanted() {
    let t = "> d7\n< d7\n> 00200000\n< 00200000\n> 00000002\n< 00000002\n> 00000000\n< 00000000\n< 1d0d\n";
    let mut brom = Brom {
        pipe: Replay::new(t),
    };
    assert!(brom.send_da(0x20_0000, &[1, 2], 0).is_err());
}

#[test]
fn xml_header() {
    assert_eq!(crate::usb::hex(&xml::header(4)), "efeeeefe0100000004000000");
}

#[test]
fn commands_read_as_mtkclient_writes_them() {
    assert_eq!(
        cmd::boot_to(0x4000_0000, 0x50c78),
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><da><version>1.0</version><command>CMD:BOOT-TO</command><arg>\
         <at_address>0x40000000</at_address><jmp_address>0x40000000</jmp_address>\
         <source_file>MEM://0x7fe83c09a04c:0x50c78</source_file></arg></da>"
    );
    assert_eq!(
        cmd::read_flash("UFS-LUA2", 0, 0x2000),
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><da><version>1.0</version><command>CMD:READ-FLASH</command><arg>\
         <partition>UFS-LUA2</partition><offset>0x0</offset><length>0x2000</length><target_file>ROM_0</target_file>\
         </arg></da>"
    );
    assert_eq!(
        cmd::notify_init_hw(),
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><da><version>1.0</version><command>CMD:NOTIFY-INIT-HW</command></da>"
    );
    assert!(cmd::set_runtime_parameter().starts_with(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><da><version>1.1</version><command>CMD:SET-RUNTIME-PARAMETER</command>\
         <arg><checksum_level>NONE</checksum_level>"
    ));
    assert!(cmd::set_runtime_parameter()
        .ends_with("</arg><adv><initialize_dram>YES</initialize_dram></adv></da>"));
    assert_eq!(
        cmd::notify_init_hw(),
        create_cmd("NOTIFY-INIT-HW", &[], "1.0")
    );
}

#[test]
fn fields() {
    let d = "<host><command>CMD:END</command><result>ERR</result><message>no</message></host>";
    assert_eq!(get_field(d, "command"), "CMD:END");
    assert_eq!(get_field(d, "message"), "no");
    assert_eq!(get_field(d, "missing"), "");
}

/// mtkclient's own capture of GET-HW-INFO from a UFS phone (`xml_lib.py`).
const UFS_HW_INFO: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<da_hw_info>
<version>1.2</version>
<ram_size>0x100000000</ram_size>
<battery_voltage>3810</battery_voltage>
<random_id>4340bfebf6ace4e325f71f7d37ab15aa</random_id>
<storage>UFS</storage>
<ufs>
    <block_size>0x1000</block_size>
    <lua0_size>0x400000</lua0_size>
    <lua1_size>0x400000</lua1_size>
    <lua2_size>0xee5800000</lua2_size>
    <lua3_size>0</lua3_size>
    <id>4D54303634474153414F32553231202000000000</id>
</ufs>
<product_id></product_id>
</da_hw_info>";

const UFS: Storage = Storage::Ufs {
    block_size: 0x1000,
    lu: [0x40_0000, 0x40_0000, 0xe_e580_0000, 0],
};

#[test]
fn ufs_storage_areas() {
    assert_eq!(Storage::parse(UFS_HW_INFO).unwrap(), UFS);
    assert_eq!(UFS.page_size(), 4096);
    assert_eq!(UFS.area(Area::User), ("UFS-LUA2".into(), 0xe_e580_0000));
    assert_eq!(UFS.area(Area::Boot1), ("UFS-LUA0".into(), 0x40_0000));
}

#[test]
fn emmc_user_area_is_the_largest() {
    let emmc = Storage::Emmc {
        block_size: 512,
        boot1: 4 << 20,
        boot2: 4 << 20,
        user: 64 << 30,
        gp: [0; 4],
    };
    assert_eq!(emmc.area(Area::User), ("EMMC-USER".into(), 64 << 30));
    assert_eq!(emmc.page_size(), 512);
}

/// Builds an agent session the way `--trace` records it.
#[derive(Default)]
struct Session(String);

impl Session {
    fn raw(&mut self, dir: char, bytes: &[u8]) -> &mut Self {
        self.0 += &Replay::line(dir, bytes);
        self
    }

    fn host(&mut self, text: &str) -> &mut Self {
        let body = [text.as_bytes(), b"\0"].concat();
        self.raw('>', &xml::header(u32::try_from(body.len()).unwrap()))
            .raw('>', &body)
    }

    fn phone(&mut self, text: &str) -> &mut Self {
        self.phone_bytes(&[text.as_bytes(), b"\0"].concat())
    }

    fn phone_bytes(&mut self, body: &[u8]) -> &mut Self {
        self.raw('<', &xml::header(u32::try_from(body.len()).unwrap()))
            .raw('<', body)
    }

    fn ack(&mut self) -> &mut Self {
        self.host("OK\0")
    }

    fn reply(&mut self, command: &str, args: &str) -> &mut Self {
        self.phone(&format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><host><version>1.0</version><command>{command}</command>{args}</host>"
        ))
    }

    fn end_ok(&mut self) -> &mut Self {
        self.reply("CMD:END", "<result>OK</result>")
    }

    fn start(&mut self) -> &mut Self {
        self.reply("CMD:START", "").ack()
    }

    /// `send_command` that ends in END/OK and START.
    fn command(&mut self, xml: &str) -> &mut Self {
        self.host(xml).phone("OK").end_ok().ack().start()
    }

    /// A command whose answer the agent sends as a file.
    fn fetch(&mut self, xml: &str, data: &[u8]) -> &mut Self {
        self.host(xml)
            .phone("OK")
            .reply("CMD:UPLOAD-FILE", "<arg><checksum>CHK_NO</checksum></arg>")
            .ack();
        self.phone(&format!("OK@{:#x}", data.len()))
            .ack()
            .phone("OK")
            .ack()
            .phone_bytes(data)
            .ack();
        self.end_ok().ack().start()
    }
}

fn ufs_da(trace: &str) -> Da<Replay> {
    Da {
        pipe: Replay::new(trace),
        storage: UFS,
        messages: Vec::new(),
        tail: None,
    }
}

/// A write of DATA at 0x1000 of the user area in 0x200-byte packets, up to
/// the agent's end of the data.
fn write_trace(s: &mut Session, data: &[u8], packets: usize) {
    let len = data.len();
    s.host(&cmd::write_flash("UFS-LUA2", 0x1000, len as u64))
        .phone("OK");
    s.reply(
        "CMD:FILE-SYS-OPERATION",
        &format!("<arg><key>FILE-SIZE</key><file_path>MEM://0x8000000:{len:#x}</file_path></arg>"),
    )
    .ack();
    s.host(&format!("OK@{len:#x}\0"));
    s.reply(
        "CMD:DOWNLOAD-FILE",
        &format!(
            "<arg><checksum>CHK_NO</checksum><source_file>MEM://0x8000000:{len:#x}</source_file>\
             <packet_length>0x200</packet_length></arg>"
        ),
    )
    .ack();
    s.host(&format!("OK@{len:#x}\0")).phone("OK");
    for chunk in data.chunks(0x200).take(packets) {
        s.host("OK@0x0\0").phone("OK");
        s.raw('>', &xml::header(u32::try_from(chunk.len()).unwrap()))
            .raw('>', chunk)
            .phone("OK");
    }
}

fn write(da: &mut Da<Replay>, data: &[u8]) -> Result<Vec<u64>, Error> {
    let mut seen = Vec::new();
    da.write_flash(
        Area::User,
        0x1000,
        data.len() as u64,
        &mut &data[..],
        &mut |n| seen.push(n),
    )?;
    Ok(seen)
}

#[test]
fn writes_flash_ending_as_the_agent_does() {
    let data: Vec<u8> = (0..0x600u32).map(|i| (i % 249) as u8).collect();
    let mut s = Session::default();
    write_trace(&mut s, &data, usize::MAX);
    s.end_ok().ack().start();
    write_trace(&mut s, &data, usize::MAX);
    s.end_ok().ack().start();
    let mut da = ufs_da(&s.0);
    assert_eq!(write(&mut da, &data).unwrap(), [0x200, 0x400, 0x600]);
    assert_eq!(da.tail, Some(xml::Tail::Direct));
    write(&mut da, &data).unwrap();
    da.pipe.assert_done();
}

#[test]
fn writes_flash_to_an_agent_that_wants_the_extra_ok() {
    let data = vec![0xa5; 0x400];
    let mut s = Session::default();
    write_trace(&mut s, &data, usize::MAX);
    s.ack().end_ok().ack().start();
    write_trace(&mut s, &data, usize::MAX);
    s.ack().end_ok().ack().start();
    let mut da = ufs_da(&s.0);
    write(&mut da, &data).unwrap();
    assert_eq!(da.tail, Some(xml::Tail::ExtraOk));
    write(&mut da, &data).unwrap();
    da.pipe.assert_done();
}

#[test]
fn a_write_the_phone_fails_says_why() {
    let data = vec![0xa5; 0x200];
    let mut s = Session::default();
    write_trace(&mut s, &data, usize::MAX);
    s.reply(
        "CMD:END",
        "<result>ERR</result><message>STATUS_WRITE_PROTECT</message>",
    )
    .ack()
    .start();
    let e = write(&mut ufs_da(&s.0), &data).unwrap_err();
    assert_eq!(
        e.to_string(),
        "the phone could not write at 0x1000: STATUS_WRITE_PROTECT"
    );
    let mut s = Session::default();
    s.host(&cmd::write_flash("UFS-LUA2", 0x1000, 0x200))
        .phone("ERR");
    assert_eq!(
        write(&mut ufs_da(&s.0), &data).unwrap_err().to_string(),
        "the phone refused the write"
    );
}

#[test]
fn a_phone_that_goes_away_mid_write_fails_it() {
    let data = vec![0xa5; 0x600];
    let mut s = Session::default();
    write_trace(&mut s, &data, 2);
    s.host("OK@0x0\0");
    let e = write(&mut ufs_da(&s.0), &data).unwrap_err();
    assert!(matches!(e, Error::Usb(_)), "{e}");
    assert!(
        write(&mut ufs_da(""), &data[..0x100]).is_err(),
        "not whole sectors"
    );
}

#[test]
fn reads_flash_acknowledging_each_packet() {
    let data: Vec<u8> = (0..=255).collect();
    let mut s = Session::default();
    s.host(&cmd::read_flash("UFS-LUA2", 0x1000, 0x200))
        .phone("OK");
    s.reply("CMD:UPLOAD-FILE", "<arg><checksum>CHK_NO</checksum></arg>")
        .ack();
    s.phone("OK@0x200").ack().phone("OK").ack();
    s.phone_bytes(&data).ack().phone("OK").ack();
    // The agent logs a line between the packets; it is skipped.
    s.raw(
        '<',
        &[0xef, 0xee, 0xee, 0xfe, 2, 0, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0],
    )
    .raw('<', b"hello");
    s.phone_bytes(&data).ack();
    s.end_ok().ack().start();
    let mut da = ufs_da(&s.0);
    let got = da.read(Area::User, 0x1000, 0x200).unwrap();
    assert_eq!(got, [&data[..], &data[..]].concat());
    assert_eq!(da.messages, ["hello"]);
    da.pipe.assert_done();
}

#[test]
fn reboots() {
    let mut s = Session::default();
    s.command(&cmd::reboot());
    ufs_da(&s.0).reboot().unwrap();
}

/// A v6 agent file with one entry, for the MT6789: stage 1 of 8 bytes and
/// stage 2 of 10, each with a 4-byte signature.
fn loader() -> Loader {
    let mut f = vec![0u8; 0x6c + 0xdc];
    f[..18].copy_from_slice(b"MTK_DOWNLOAD_AGENT");
    f[0x20..0x29].copy_from_slice(b"MTK_DA_v6");
    f[0x68] = 1;
    let e = 0x6c;
    for (at, v) in [
        (0, 0xdadau16),
        (2, 0x1208),
        (4, 0x8a00),
        (6, 0xca00),
        (18, 3),
    ] {
        f[e + at..e + at + 2].copy_from_slice(&v.to_le_bytes());
    }
    let base = u32::try_from(f.len()).unwrap();
    let regions = [
        (base, 8, 0x20_0000, 4, 4),
        (base, 8, 0x20_0000, 4, 4),
        (base + 8, 10, 0x4000_0000, 6, 4),
    ];
    for (i, region) in regions.into_iter().enumerate() {
        let (offset, len, addr, start, sig) = region;
        for (j, v) in [offset, len, addr, start, sig].into_iter().enumerate() {
            let at = e + 20 + i * 20 + j * 4;
            f[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    f.extend(b"STAGE1..");
    f.extend(b"STAGE2sig!");
    Loader::parse(f).unwrap()
}

#[test]
fn parses_a_v6_agent_file() {
    let l = loader();
    assert!(l.v6);
    let e = l.entry(0x1208, 0xca00, 0).unwrap();
    let (s1, s2) = l.stages(e).unwrap();
    assert_eq!(
        (s1.data, s1.addr, s1.sig_len),
        (&b"STAGE1.."[..], 0x20_0000, 4)
    );
    assert_eq!((s2.data, s2.addr), (&b"STAGE2sig!"[..], 0x4000_0000));
    assert!(
        l.entry(0x1208, 0xc900, 0).is_none(),
        "an agent for a later chip revision"
    );
    assert!(l.entry(0x0766, 0, 0).is_none());
}

#[test]
fn starts_the_phones_own_agent() {
    let mut s = Session::default();
    s.0 += "> d7\n< d7\n> 00200000\n< 00200000\n> 00000008\n< 00000008\n> 00000004\n< 00000004\n< 0000\n";
    s.raw('>', b"STAGE1..")
        .raw('>', b"")
        .raw('<', &[0x12, 0x34, 0, 0]);
    s.0 += "> d5\n< d5\n> 00200000\n< 00200000\n< 0000\n";
    s.start();
    s.command(&cmd::set_runtime_parameter());
    s.command(&cmd::host_supported_commands())
        .command(&cmd::notify_init_hw());
    // SET-HOST-INFO carries the time.
    let info = cmd::set_host_info("20261217T080000");
    s.raw('>', &xml::header(u32::try_from(info.len() + 1).unwrap()))
        .0 += "> *\n";
    s.phone("OK").end_ok().ack().start();
    // Stage 2 goes without its 4-byte signature.
    s.host(&cmd::boot_to(0x4000_0000, 6)).phone("OK");
    s.reply(
        "CMD:DOWNLOAD-FILE",
        "<arg><checksum>CHK_NO</checksum><info>2nd-DA</info><source_file>MEM://0x7fe83c09a04c:0x6</source_file>\
         <packet_length>0x1000</packet_length></arg>",
    )
    .ack();
    s.host("OK@0x6\0").phone("OK").host("OK@0x0\0").phone("OK");
    s.raw('>', &xml::header(6)).raw('>', b"STAGE2").phone("OK");
    s.end_ok().ack().start();
    s.command(&cmd::host_supported_commands())
        .command(&cmd::notify_init_hw());
    s.command(&cmd::can_higher_usb_speed());
    s.fetch(
        &cmd::get_sys_property("DA.SLA"),
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?><da><item key=\"DA.SLA\">DISABLED</item></da>",
    );
    s.fetch(&cmd::get_hw_info(), UFS_HW_INFO.as_bytes());
    s.fetch(&cmd::emmc_control("LIFE-CYCLE-STATUS"), b"OK\0");
    let da = Da::start(
        Brom {
            pipe: Replay::new(&s.0),
        },
        &mt6789(),
        &loader(),
    )
    .unwrap();
    assert_eq!(da.storage, UFS);
    da.pipe.assert_done();
}

#[test]
fn refuses_a_phone_that_wants_sla() {
    let id = Identity {
        target: TargetConfig(0x2),
        ..mt6789()
    };
    assert!(Da::start(
        Brom {
            pipe: Replay::new("")
        },
        &id,
        &loader()
    )
    .is_err());
}

/// A disk with 4 KiB sectors: the GPT header in sector 1, four entries
/// (two used) from sector 2.
fn disk() -> Vec<u8> {
    const S: usize = 4096;
    let mut d = vec![0u8; 3 * S];
    for (i, (name, first, last)) in [("lk_a", 6u64, 1029u64), ("userdata", 2048, 4095)]
        .into_iter()
        .enumerate()
    {
        let e = &mut d[2 * S + i * 128..2 * S + (i + 1) * 128];
        e[..16].fill(0xaa);
        e[32..40].copy_from_slice(&first.to_le_bytes());
        e[40..48].copy_from_slice(&last.to_le_bytes());
        for (j, c) in name.encode_utf16().enumerate() {
            e[56 + 2 * j..58 + 2 * j].copy_from_slice(&c.to_le_bytes());
        }
    }
    let entries_crc = crc32fast::hash(&d[2 * S..2 * S + 4 * 128]);
    let h = &mut d[S..S + 92];
    h[..8].copy_from_slice(b"EFI PART");
    h[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    h[12..16].copy_from_slice(&92u32.to_le_bytes());
    h[24..32].copy_from_slice(&1u64.to_le_bytes());
    h[32..40].copy_from_slice(&8191u64.to_le_bytes());
    h[72..80].copy_from_slice(&2u64.to_le_bytes());
    h[80..84].copy_from_slice(&4u32.to_le_bytes());
    h[84..88].copy_from_slice(&128u32.to_le_bytes());
    h[88..92].copy_from_slice(&entries_crc.to_le_bytes());
    let crc = crc32fast::hash(h);
    h[16..20].copy_from_slice(&crc.to_le_bytes());
    d
}

#[test]
fn reads_a_gpt_with_4k_sectors() {
    let d = disk();
    let h = gpt::Header::parse(&d, 4096).unwrap();
    assert_eq!(h.end(4096), 3 * 4096);
    assert_eq!(
        gpt::partitions(&h, &d, 4096).unwrap(),
        [
            gpt::Partition {
                name: "lk_a".into(),
                offset: 6 * 4096,
                size: 4 << 20
            },
            gpt::Partition {
                name: "userdata".into(),
                offset: 2048 * 4096,
                size: 2048 * 4096
            },
        ]
    );
    assert!(
        gpt::Header::parse(&d, 512).is_err(),
        "no GPT with 512-byte sectors"
    );
}

#[test]
fn refuses_a_damaged_gpt() {
    let mut d = disk();
    d[4096 + 40] ^= 1;
    assert!(gpt::Header::parse(&d, 4096).is_err());
    let mut d = disk();
    d[2 * 4096 + 60] ^= 1;
    let h = gpt::Header::parse(&d, 4096).unwrap();
    assert!(gpt::partitions(&h, &d, 4096).is_err());
}

#[test]
fn manifests_describe_the_installs() {
    let q25 = device::find("zinwa-q25").unwrap();
    assert_eq!(
        (q25.install.protocol, q25.install.hwcode),
        (Protocol::MtkDa, Some(0x1208))
    );
    let sessions = q25.install.sessions();
    let order: Vec<&str> = sessions
        .iter()
        .flat_map(|s| s.iter().map(|w| w.partition.as_str()))
        .collect();
    assert_eq!(order, ["lk_a", "lk_b", "userdata"]);
    assert!(
        sessions.iter().all(|s| s.len() == 1),
        "the Q25 takes one write per session"
    );
    assert_eq!(q25.install.write[0].splice, Some(Splice::Lk));
    let mp01 = device::find("minimal-mp01").unwrap();
    assert_eq!(
        (mp01.install.protocol, mp01.install.product.as_deref()),
        (Protocol::Fastboot, Some("Z10"))
    );
    assert_eq!(mp01.install.sessions().len(), 1);
    assert_eq!(
        device::find("jolla-jp2601")
            .unwrap()
            .install
            .set_active
            .as_deref(),
        Some("b")
    );
}

/// The header and entry table of mtkclient's `MTK_DA_V6.bin`, the agent
/// file q25-install uses: its first 2088 bytes, which hold no agent code.
#[test]
fn reads_the_entry_table_of_mtkclients_agent_file() {
    let l =
        Loader::parse(include_bytes!("../tests/fixtures/MTK_DA_V6.header.bin").to_vec()).unwrap();
    assert!(l.v6);
    let e = l.entry(0x1208, 0xca00, 0).unwrap();
    let r = |i: usize| {
        (
            e.regions[i].offset,
            e.regions[i].len,
            e.regions[i].addr,
            e.regions[i].sig_len,
        )
    };
    assert_eq!(r(1), (0x0063_54bc, 0x60a10, 0x20_0000, 0x100));
    assert_eq!(r(2), (0x0069_5ed4, 0x50d78, 0x4000_0000, 0x100));
    assert!(l.stages(e).is_err(), "the stages are not in the fixture");
}

#[test]
fn sizes_for_people() {
    assert_eq!(crate::human_size(512), "512 B");
    assert_eq!(crate::human_size(4096), "4.0 KiB");
    assert_eq!(crate::human_size(3 << 19), "1.5 MiB");
    assert_eq!(crate::human_size(64 << 30), "64.0 GiB");
}

/// A phone with only `lk_a`, 0x200 bytes at 0x1000 of the user area.
fn lk_table() -> crate::Table {
    crate::Table {
        raw: Vec::new(),
        partitions: vec![gpt::Partition {
            name: "lk_a".into(),
            offset: 0x1000,
            size: 0x200,
        }],
    }
}

/// Backs up `lk_a` into a new attempt in ROOT, then restarts the phone.
fn back_up_lk(da: &mut Da<Replay>, root: &std::path::Path) -> Result<std::path::PathBuf, Error> {
    let table = lk_table();
    da.restart_after(|da| {
        let images = backup::plan(&["lk_a".into()], &table, 0)?;
        let time = "2026-12-18T09:30:05Z".parse().unwrap();
        let attempt = backup::Attempt::create(root, "q25", time)?;
        backup::run(
            attempt,
            da,
            &table,
            &images,
            &Identity::default(),
            &mut |_| {},
        )
    })
}

#[test]
fn restarts_after_a_refused_backup() {
    let mut s = Session::default();
    s.command(&cmd::reboot());
    let mut da = ufs_da(&s.0);
    let e = da
        .restart_after(|_| backup::plan(&["boot_a".into()], &lk_table(), 0))
        .unwrap_err();
    assert_eq!(e.to_string(), "the phone has no boot_a; nothing was read");
    da.pipe.assert_done();
}

#[test]
fn restarts_after_a_failed_read() {
    let root = tempfile::tempdir().unwrap();
    let mut s = Session::default();
    s.host(&cmd::read_flash("UFS-LUA2", 0x1000, 0x200))
        .phone("ERR");
    s.command(&cmd::reboot());
    let mut da = ufs_da(&s.0);
    let e = back_up_lk(&mut da, root.path()).unwrap_err();
    assert_eq!(e.to_string(), "the download agent does not read flash");
    da.pipe.assert_done();
}

#[test]
fn restarts_after_a_backup_that_fails_its_check() {
    let root = tempfile::tempdir().unwrap();
    let data = vec![0x5a; 0x200];
    let mut s = Session::default();
    s.host(&cmd::read_flash("UFS-LUA2", 0x1000, 0x200))
        .phone("OK");
    s.reply("CMD:UPLOAD-FILE", "<arg><checksum>CHK_NO</checksum></arg>")
        .ack();
    s.phone("OK@0x200").ack().phone("OK").ack();
    s.phone_bytes(&data).ack();
    s.end_ok().ack().start();
    s.command(&cmd::reboot());
    let mut da = ufs_da(&s.0);
    let table = lk_table();
    let e = da
        .restart_after(|da| {
            let images = backup::plan(&["lk_a".into()], &table, 0)?;
            let time = "2026-12-18T09:30:05Z".parse().unwrap();
            let mut attempt = backup::Attempt::create(root.path(), "q25", time)?;
            attempt.save(da, &table, &images[0], &mut |_| {})?;
            std::fs::write(attempt.dir().join("lk_a.img"), [0; 0x200]).unwrap();
            attempt.finish(&Identity::default(), &images)
        })
        .unwrap_err();
    assert_eq!(e.to_string(), "the backup failed its check: lk_a (damaged)");
    da.pipe.assert_done();
}

#[test]
fn restarts_after_a_backup() {
    let root = tempfile::tempdir().unwrap();
    let data = vec![0x5a; 0x200];
    let mut s = Session::default();
    s.host(&cmd::read_flash("UFS-LUA2", 0x1000, 0x200))
        .phone("OK");
    s.reply("CMD:UPLOAD-FILE", "<arg><checksum>CHK_NO</checksum></arg>")
        .ack();
    s.phone("OK@0x200").ack().phone("OK").ack();
    s.phone_bytes(&data).ack();
    s.end_ok().ack().start();
    s.command(&cmd::reboot());
    let mut da = ufs_da(&s.0);
    let dir = back_up_lk(&mut da, root.path()).unwrap();
    assert_eq!(std::fs::read(dir.join("lk_a.img")).unwrap(), data);
    da.pipe.assert_done();
}

#[test]
fn a_failed_restart_is_reported_after_the_failure_it_follows() {
    let mut s = Session::default();
    s.host(&cmd::reboot()).phone("ERR");
    let mut da = ufs_da(&s.0);
    let e = da
        .restart_after(|_| backup::plan(&["boot_a".into()], &lk_table(), 0))
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        "the phone has no boot_a; nothing was read; the phone did not restart: Failed(\"ERR\")"
    );
    da.pipe.assert_done();
}

#[test]
fn the_gadget_serial_tells_how_far_the_first_start_is() {
    use crate::usb::FirstStart;
    assert_eq!(
        FirstStart::from_serial(Some("postmarketOS")),
        FirstStart::Started
    );
    assert_eq!(FirstStart::from_serial(None), FirstStart::Started);
    assert_eq!(
        FirstStart::from_serial(Some("marathon-grown")),
        FirstStart::Grown
    );
    assert_eq!(
        FirstStart::from_serial(Some("marathon-ready")),
        FirstStart::Ready
    );
    assert!(FirstStart::Started < FirstStart::Grown && FirstStart::Grown < FirstStart::Ready);
}
