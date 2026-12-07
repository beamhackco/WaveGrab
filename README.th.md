<div align="center">

<img src="assets/icon-256.png" width="128" height="128" alt="ไอคอน WaveGrab">

# WaveGrab

[![100% Rust](https://img.shields.io/badge/100%25-Rust-1EB555?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Windows 10 · 11](https://img.shields.io/badge/Windows_10_·_11-native-1EB555)](https://github.com/beamhackco/WaveGrab/releases/latest)
[![Release](https://img.shields.io/github/v/release/beamhackco/WaveGrab?label=release&color=1EB555)](https://github.com/beamhackco/WaveGrab/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-1EB555)](LICENSE)

**วางลิงก์ YouTube หรือ Spotify ได้ไฟล์ WAV หรือ MP3 แล้วลากเวฟฟอร์มเข้า DAW ได้ทันที**<br>
หรือพิมพ์ชื่อเพลงแล้วเลือกศิลปินที่ถูกต้องจากรายการที่มีภาพปก WaveGrab ใช้สตรีมเสียงที่ดีที่สุดที่ YouTube มี
แปลงด้วย FFmpeg เพียงครั้งเดียว แล้วให้ฟังตัวอย่างและตัดช่วงได้ในหน้าต่างเดียว

*"Burdened with glorious waveforms."*

[![ดาวน์โหลดสำหรับ Windows](https://img.shields.io/badge/Download_for_Windows-1EB555?style=for-the-badge&logo=data:image/svg%2Bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0xMSAzaDJ2MTAuMmwzLjYtMy42IDEuNCAxLjQtNiA2LTYtNiAxLjQtMS40IDMuNiAzLjZWM3pNNCAxOWgxNnYySDR6Ii8%2BPC9zdmc%2B)](https://github.com/beamhackco/WaveGrab/releases/latest/download/WaveGrab.exe)

**[ดาวน์โหลด WaveGrab](https://github.com/beamhackco/WaveGrab/releases/latest)** · [วิธีใช้](#วิธีใช้) · [English](README.md)

</div>

![WaveGrab ที่มีเพลงดาวน์โหลดแล้วสามเพลง เพลงหนึ่งหยุดเล่นไว้กลางเพลง อีกเพลงเลือกช่วงไว้](docs/main-th.png)

## วิธีใช้

1. เปิด `WaveGrab.exe` ครั้งแรกให้กด **ติดตั้งเครื่องมือ** (ดูหัวข้อ "เครื่องมือ" ด้านล่าง)
2. วางลิงก์แล้วกด **ดาวน์โหลด** วางหลายลิงก์พร้อมกันได้ โดยเว้นวรรคคั่นแต่ละลิงก์
   - YouTube / YouTube Music: วิดีโอ เพลย์ลิสต์ อัลบั้ม
   - Spotify: เพลง อัลบั้ม เพลย์ลิสต์ (100 เพลงแรกของเพลย์ลิสต์)

   หรือ**พิมพ์ชื่อเพลง** ใต้ช่องพิมพ์จะมีรายการเพลงที่ตรงกันขึ้นมา แต่ละเพลงมีภาพปก ชื่อศิลปิน
   อัลบั้ม และความยาว เลือกเวอร์ชันที่ต้องการได้ง่าย คลิกเพลงเพื่อดาวน์โหลด หรือใช้ปุ่ม ↑ ↓ แล้วกด Enter
   แท็บ **เพลง** แสดงเพลงทางการใน YouTube Music ส่วนแท็บ **วิดีโอ** แสดงมิวสิกวิดีโอและคลิปอื่น ๆ
   โดยดึงชื่อศิลปินจากชื่อวิดีโอ และบอกว่าใครเป็นคนอัปโหลด กด Esc เพื่อปิดรายการ

   ![พิมพ์ "heaven" แล้วขึ้นรายการเพลงชื่อ Heaven ของศิลปินหลายคน พร้อมภาพปก อัลบั้ม และความยาว](docs/search-th.png)

3. เลือก **WAV** หรือ **MP3** และคุณภาพก่อนกดดาวน์โหลด แต่ละเพลงจะใช้ค่าที่ตั้งไว้ตอนเพิ่มเข้าคิว
4. เมื่อเพลงโหลดเสร็จ:
   - **ลากเวฟฟอร์ม**ไปวางใน DAW ได้เลย ทั้งบนแทร็ก หน้า arrangement หรือแซมเพลอร์
   - **คลิก**ตรงไหนของเวฟฟอร์มก็ได้เพื่อเล่นจากจุดนั้น กด **Space** เพื่อหยุดชั่วคราว แถบปรับเสียงสำหรับ
     ฟังตัวอย่างอยู่ที่แถบล่าง (ค่าเริ่มต้น 50% คลิกรูปลำโพงเพื่อปิดเสียง) ปรับแค่เสียงที่ได้ยิน ไม่มีผลกับไฟล์
   - **✂ ตัดช่วง** (หรือกด Shift ค้างแล้วลาก) เพื่อเลือกบางส่วนของเพลง แล้วลากในช่วงที่เลือกเพื่อวาง
     แค่ส่วนนั้น ช่วงที่ตัดจะบันทึกเป็น WAV ในโฟลเดอร์ `Slices\` ภายในโฟลเดอร์ดาวน์โหลด
   - คลิกขวาเพื่อ *แสดงในโฟลเดอร์*, *คัดลอกที่อยู่ไฟล์* และ *เปิดหน้าต้นทาง*

**ภาษา:** สวิตช์ **EN | ไทย** ที่แถบด้านบนเปลี่ยนภาษาทั้งแอประหว่างอังกฤษกับไทย รวมถึงข้อความสถานะ
และข้อผิดพลาด เปิดครั้งแรก WaveGrab จะใช้ภาษาไทยถ้าภาษาแสดงผลของ Windows เป็นไทย และจะจำภาษาที่เลือกไว้

เพลงที่โหลดเสร็จแล้วจะยังอยู่ในรายการเมื่อเปิดแอปครั้งถัดไป การลบเพลงออกจากรายการจะไม่ลบไฟล์ในเครื่อง

## คุณภาพเสียง

WaveGrab ดาวน์โหลดสตรีมเสียงที่ดีที่สุดที่ YouTube มีเสมอ (ปกติเป็น Opus 130–160 kbps ที่ 48 kHz)
ตามที่ YouTube ส่งมาโดยไม่แตะต้อง แล้วแปลงด้วย FFmpeg **เพียงครั้งเดียว**:

| รูปแบบ | ตัวเลือก | หมายเหตุ |
|---|---|---|
| WAV | **32-bit float** (ค่าเริ่มต้น), 24-bit, 16-bit | 32-bit float คือสำเนาที่ตรงกับเสียงที่ถอดรหัสออกมาทุกประการ ส่วน 16-bit ใส่ dither ให้ |
| MP3 | **320 kbps CBR** (ค่าเริ่มต้น), V0, 256, 192, 128 | เข้ารหัสครั้งเดียวจากสตรีมต้นฉบับ พร้อมแท็กและภาพปก |
| Sample rate | **ตามต้นฉบับ** (ค่าเริ่มต้น), 48 kHz, 44.1 kHz | แปลงอัตราด้วยคุณภาพระดับ SoX เมื่อ FFmpeg รองรับ |

ตั้งค่าสูงขึ้นจะเก็บทุกอย่างที่ต้นฉบับมีไว้ครบ แต่เพิ่มรายละเอียดที่ต้นฉบับไม่มีไม่ได้

**Spotify:** เสียงของ Spotify มีการป้องกัน DRM WaveGrab จึงไม่แตะเสียงนั้นเลย แต่จะอ่านชื่อเพลง ศิลปิน
และความยาวจากหน้า embed สาธารณะของ Spotify (ไม่ต้องมีบัญชี) แล้วดาวน์โหลดเพลงเดียวกันจาก YouTube Music
แต่ละตัวเลือกจะได้คะแนนจากชื่อเพลง ศิลปิน และความยาว ส่วนเวอร์ชันรีมิกซ์ แสดงสด คัฟเวอร์ และอัดใหม่
จะถูกหักคะแนน การ์ดเพลงจะบอกว่าใช้คลิปไหน และเตือนเมื่อไม่แน่ใจว่าตรงเพลง

**YouTube Premium:** ที่ **ตั้งค่า** → *ใช้บัญชีจากเบราว์เซอร์* yt-dlp จะใช้บัญชี YouTube ที่ล็อกอินไว้
ในเบราว์เซอร์ ทำให้โหลดวิดีโอที่จำกัดอายุได้ และบัญชี Premium จะได้สตรีม 256 kbps บน YouTube Music
Firefox ใช้ได้ดีที่สุด

## เครื่องมือ

WaveGrab ใช้โปรแกรมภายนอก 3 ตัว ปุ่ม **ติดตั้งเครื่องมือ** จะดาวน์โหลดจากหน้า release ทางการบน GitHub
มาไว้ในโฟลเดอร์ `tools\` ข้างไฟล์ exe:

- **yt-dlp** ใช้ดึงเสียง อัปเดตตัวเองทุกไม่กี่วัน ปิดได้ในหน้าตั้งค่า
- **FFmpeg** ใช้แปลงไฟล์เสียง ตัวที่โปรเจกต์ yt-dlp build ไว้มี LAME สำหรับ MP3
- **Deno** ใช้รันการตรวจ JavaScript ของ YouTube ซึ่ง yt-dlp ต้องใช้ตั้งแต่ปลายปี 2025 ถ้ามี Node.js 22
  ขึ้นไปอยู่แล้วจะข้ามตัวนี้

ถ้าในเครื่องมีเครื่องมือเหล่านี้อยู่ใน PATH และใช้งานได้ดีพอ WaveGrab จะใช้ตัวนั้น

## ไฟล์

- ไฟล์ที่ดาวน์โหลดจะไปที่ `Music\WaveGrab` เปลี่ยนได้ด้วยปุ่มโฟลเดอร์
- การตั้งค่า รายการเพลง (`library.json`) และ `tools\` จะอยู่ข้างไฟล์ exe ถ้าโฟลเดอร์นั้นเขียนไฟล์ได้
  ถ้าไม่ได้จะไปอยู่ที่ `%LOCALAPPDATA%\WaveGrab` ตั้งตัวแปรสภาพแวดล้อม `WAVEGRAB_HOME`
  เพื่อใช้โฟลเดอร์อื่น

## การ build

```powershell
cargo build --release
```

ไฟล์ที่ build ได้จะอยู่ที่ `target\` ถ้าโปรเจกต์อยู่ในโฟลเดอร์ที่ซิงก์ เช่น OneDrive ย้ายไปที่อื่นได้ด้วยไฟล์
`.cargo\config.toml` ในเครื่อง (git ไม่เก็บไฟล์นี้) เช่น `[build]`
`target-dir = "C:/Users/<ชื่อผู้ใช้>/.wavegrab/target"` ส่วน `build.rs` ฝัง `assets\wavegrab.ico` และข้อมูลเวอร์ชันลงในไฟล์ exe
ซึ่งต้องใช้ `rc.exe` จาก Windows SDK ถ้าจะวาดไอคอนใหม่ ให้รัน `python scripts/make_icon.py`
(ต้องมี Pillow) การเชื่อมต่อ TLS ใช้ SChannel ของ Windows เอง จึงไม่ต้องมี C toolchain สำหรับส่วนเข้ารหัส

คำสั่งสำหรับตรวจสอบ (แสดงผลในคอนโซล):

```text
WaveGrab.exe --tools                     เครื่องมือที่หาเจอ
WaveGrab.exe --resolve <link>            ลิงก์นี้มีเพลงอะไรบ้าง
WaveGrab.exe --search [videos] <name>    รายการเพลงที่ขึ้นเมื่อพิมพ์ชื่อเพลง
WaveGrab.exe --match <spotify link>      แต่ละเพลงจับคู่กับคลิปไหนใน YouTube Music
WaveGrab.exe --grab <link>               ดาวน์โหลดเต็มรูปแบบด้วยค่าที่ตั้งไว้
WaveGrab.exe --convert <file> <dir> wav f32 orig [cover]
WaveGrab.exe --peaks <file>
WaveGrab.exe --slice <file> <start> <end>
```

ตอนทดสอบ `--grab` รับค่าจากตัวแปรสภาพแวดล้อมแทนค่าที่บันทึกไว้ได้ การตั้งค่าและโฟลเดอร์ดาวน์โหลด
จึงไม่ถูกแก้: `WAVEGRAB_OUT` (โฟลเดอร์), `WAVEGRAB_FORMAT` (`wav`/`mp3`), `WAVEGRAB_QUALITY`
(`f32`, `s24`, `s16`, `320`, `v0`, `192`) และ `WAVEGRAB_RATE=44100`

`cargo run --example droptarget` เปิดหน้าต่างทดสอบที่บันทึกชื่อไฟล์ที่ลากมาวาง ใช้ตรวจการลากไฟล์ออก
โดยไม่ต้องเปิด DAW

## โครงสร้างโค้ด

| ไฟล์ | หน้าที่ |
|---|---|
| `src/resolve.rs` | ลิงก์ → รายการเพลง (ข้อมูลจากหน้า embed ของ Spotify, ขยายเพลย์ลิสต์ด้วย yt-dlp) |
| `src/ytmusic.rs` | ค้นหาใน YouTube Music (รายการเพลง และการจับคู่เพลงจาก Spotify) |
| `src/pipeline.rs` | ดาวน์โหลดด้วย yt-dlp → แปลงด้วย FFmpeg → แท็ก/ภาพปก → เวฟฟอร์ม |
| `src/waveform.rs` | ถอดรหัสไฟล์ที่ได้เป็นค่า min/max/RMS ทุก 5 ms สำหรับวาดเวฟฟอร์ม |
| `src/dragout.rs` | ลากไฟล์ไปแอปอื่นผ่าน Windows shell (`SHDoDragDrop`) แบบเดียวกับ Explorer |
| `src/player.rs` | เล่นเสียงตัวอย่าง (rodio) |
| `src/tools.rs` | ค้นหา ติดตั้ง และอัปเดต yt-dlp / FFmpeg / Deno |
| `src/app.rs` | หน้าต่างโปรแกรม |
| `src/i18n.rs` | อังกฤษ/ไทย: เขียน `t("English", "ไทย")` ไว้ข้างข้อความแต่ละจุด |

ดาวน์โหลดเฉพาะเสียงที่คุณมีสิทธิ์ใช้งานเท่านั้น

## สัญญาอนุญาต

WaveGrab เผยแพร่ภายใต้ [MIT License](LICENSE) ส่วน yt-dlp, FFmpeg และ Deno ที่ปุ่ม **ติดตั้งเครื่องมือ**
ดาวน์โหลดมา เป็นโปรแกรมแยกต่างหากที่มีสัญญาอนุญาตของตัวเอง (FFmpeg ตัวที่ใช้เป็น GPL)
