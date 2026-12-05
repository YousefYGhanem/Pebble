// Windows services (native/*.cs). M1: processes and windows (jump to terminal, typing a reply), toasts.
// M2: sound (volume, mixer, media, Pebble's own sounds), power mode, radios, CPU and memory, idle time.
pub mod process;
pub mod toast;
pub mod window;
pub mod audio;
pub mod idle;
pub mod media;
pub mod mixer;
pub mod power;
pub mod radios;
pub mod sound;
pub mod sysinfo;
