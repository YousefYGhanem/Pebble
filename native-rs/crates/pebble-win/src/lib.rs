// Windows services (native/*.cs). M1: processes and windows (jump to terminal, typing a reply), toasts.
// M2: sound (volume, mixer, media, Pebble's own sounds), power mode, radios, CPU and memory, idle time.
pub mod process;
pub mod toast;
pub mod window;
pub mod word;
pub mod audio;
pub mod idle;
pub mod media;
pub mod mixer;
pub mod package;
pub mod power;
pub mod radios;
pub mod sound;
pub mod startup;
pub mod userpath;
pub mod sysinfo;
// M3 (Pip's page): capturing a window, speech, dictation, the colour under the mouse.
pub mod capture;
pub mod dictate;
pub mod pick;
pub mod speech;
// M4 (PC page, game mode, peeks): accessory batteries, GPU and temperatures, full screen, peek sources, disk space.
pub mod accessories;
pub mod disk;
pub mod fullscreen;
pub mod peeks;
pub mod ports;
pub mod sensors;
