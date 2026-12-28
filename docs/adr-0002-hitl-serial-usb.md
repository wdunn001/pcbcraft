# ADR 0002: Serial and USB providers for hardware in the loop

Status: Proposed. Part of #469 (roadmap id SIM-7-01). Epic: hardware in the loop. Depends on: #562 (SIM-5-01, the in-circuit simulator).

## 1. Decision

Two provider traits cover the physical layer of hardware in the loop testing: `SerialPort` for byte streams and `UsbDevice` for USB transfers. Each trait has three implementation kinds: a native one on the host operating system where one is allowed, a browser one that calls the Web API, and an in-memory one for tests. Version one adds one native dependency, the `serialport` crate, for `SerialPort` only. Version one adds no native USB dependency. A second native dependency needs owner approval.

## 2. Native serial crate

The candidate native serial crate is `serialport` 4.10.1, licence MPL-2.0 (https://crates.io/crates/serialport). `deny.toml` already allows MPL-2.0 as an unmodified dependency. The default feature `libudev` links the system libudev on Linux. The dependency line should use `default-features = false`, then confirm port enumeration still reports enough to pick a device.

## 3. Implementations

| Trait | Native | Browser | In-memory |
| --- | --- | --- | --- |
| `SerialPort` | `serialport` on Linux, Windows and macOS | WebSerial (`navigator.serial`) | Byte buffer with queued writes |
| `UsbDevice` | None in version one (CDC-ACM uses `SerialPort`) | WebUSB (`navigator.usb`) | Byte buffer with queued writes |

The browser implementation uses `wasm-bindgen` to call the Web API. Each call happens on the UI thread and uses an async method that the caller awaits. The in-memory implementation lives in the same file as the trait. It stores bytes in a bounded buffer and returns the last queued write when `read` is called.

When instrument and probe USB classes arrive, evaluate `nusb` (Apache-2.0 OR MIT) as a second native dependency. That choice is open until the owner approves it.

## 4. Browser APIs

WebSerial exposes `navigator.serial` with `requestPort()`, `open(options)`, `readable` and `writable` streams. WebUSB exposes `navigator.usb` with `requestDevice()`, `claimInterface()`, `transferIn()` and `transferOut()`. Both APIs require a user gesture (a click) and a secure context (HTTPS or localhost). The browser implementation calls `requestPort` or `requestDevice` on the first call that needs a device; subsequent calls use the same device until it is closed or the page is reloaded.

Browser support follows MDN browser compatibility data (https://github.com/mdn/browser-compat-data/blob/main/api/Serial.json and https://github.com/mdn/browser-compat-data/blob/main/api/USB.json).

| API | Chrome | Edge | Firefox | Safari | Chrome Android | Firefox Android |
| --- | --- | --- | --- | --- | --- | --- |
| WebSerial | 89 | follows Chrome | 151 | no | 148 (138 for Bluetooth serial only) | no |
| WebUSB | 61 | follows Chrome | no | no | follows Chrome | no |

## 5. Fallback when the API is missing

The trait returns `Unavailable` with a plain reason when `navigator.serial` or `navigator.usb` is absent. The browser implementation tests for the object, not the browser name. The UI asks the trait and never branches on a browser flag.
