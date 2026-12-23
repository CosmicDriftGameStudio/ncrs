//! The system services a user meets in a task list: which processes belong
//! together, and what they do in plain words.

use ncrs_i18n::Msg;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServiceNote {
    Spotlight,
    Screen,
    Sound,
    Bluetooth,
    Wifi,
    SystemLog,
    Kernel,
    StartsPrograms,
    CloudSync,
    Photos,
    Backup,
    Security,
    Updates,
    Network,
    FileSearch,
    Malware,
    SharedServices,
    WindowsCore,
    Settings,
    Explorer,
}

impl ServiceNote {
    pub const fn text(self) -> Msg {
        match self {
            Self::Spotlight => Msg::MonitorServiceSpotlight,
            Self::Screen => Msg::MonitorServiceScreen,
            Self::Sound => Msg::MonitorServiceSound,
            Self::Bluetooth => Msg::MonitorServiceBluetooth,
            Self::Wifi => Msg::MonitorServiceWifi,
            Self::SystemLog => Msg::MonitorServiceSystemLog,
            Self::Kernel => Msg::MonitorServiceKernel,
            Self::StartsPrograms => Msg::MonitorServiceStartsPrograms,
            Self::CloudSync => Msg::MonitorServiceCloudSync,
            Self::Photos => Msg::MonitorServicePhotos,
            Self::Backup => Msg::MonitorServiceBackup,
            Self::Security => Msg::MonitorServiceSecurity,
            Self::Updates => Msg::MonitorServiceUpdates,
            Self::Network => Msg::MonitorServiceNetwork,
            Self::FileSearch => Msg::MonitorServiceFileSearch,
            Self::Malware => Msg::MonitorServiceMalware,
            Self::SharedServices => Msg::MonitorServiceSharedServices,
            Self::WindowsCore => Msg::MonitorServiceWindowsCore,
            Self::Settings => Msg::MonitorServiceSettings,
            Self::Explorer => Msg::MonitorServiceExplorer,
        }
    }
}

/// The common name and the explanation of a known service, by process name
/// without `.exe`.
pub fn lookup(process: &str) -> Option<(&'static str, ServiceNote)> {
    use ServiceNote as Note;
    Some(match process {
        "mds" | "mds_stores" | "mdworker" | "mdworker_shared" | "mdsync" | "corespotlightd" => {
            ("Spotlight", Note::Spotlight)
        }
        "WindowServer" => ("WindowServer", Note::Screen),
        "coreaudiod" => ("Core Audio", Note::Sound),
        "bluetoothd" => ("Bluetooth", Note::Bluetooth),
        "airportd" | "wifid" => ("Wi-Fi", Note::Wifi),
        "logd" => ("logd", Note::SystemLog),
        "kernel_task" => ("kernel_task", Note::Kernel),
        "launchd" => ("launchd", Note::StartsPrograms),
        "bird" | "cloudd" | "fileproviderd" => ("iCloud", Note::CloudSync),
        "photoanalysisd" | "photolibraryd" | "mediaanalysisd" => ("Photos", Note::Photos),
        "backupd" => ("Time Machine", Note::Backup),
        "trustd" | "syspolicyd" | "XprotectService" => ("Gatekeeper", Note::Security),
        "softwareupdated" => ("Software Update", Note::Updates),
        "Xorg" => ("Xorg", Note::Screen),
        "Xwayland" => ("Xwayland", Note::Screen),
        "gnome-shell" => ("GNOME Shell", Note::Screen),
        "kwin_wayland" | "kwin_x11" => ("KWin", Note::Screen),
        "pipewire" | "pipewire-pulse" | "wireplumber" => ("PipeWire", Note::Sound),
        "pulseaudio" => ("PulseAudio", Note::Sound),
        "NetworkManager" => ("NetworkManager", Note::Network),
        "wpa_supplicant" => ("wpa_supplicant", Note::Wifi),
        // Linux cuts process names after 15 characters.
        "tracker-miner-fs-3" | "tracker-miner-f" => ("Tracker", Note::FileSearch),
        "baloo_file" => ("Baloo", Note::FileSearch),
        "dwm" => ("Desktop Window Manager", Note::Screen),
        "svchost" => ("Service Host", Note::SharedServices),
        "MsMpEng" => ("Microsoft Defender", Note::Malware),
        "SearchIndexer" | "SearchHost" => ("Windows Search", Note::FileSearch),
        "audiodg" => ("Windows Audio", Note::Sound),
        "System" => ("System", Note::WindowsCore),
        "Registry" => ("Registry", Note::Settings),
        "explorer" => ("Windows Explorer", Note::Explorer),
        "TiWorker" | "TrustedInstaller" => ("Windows Update", Note::Updates),
        "systemd" => ("systemd", Note::StartsPrograms),
        other if other.starts_with("systemd-") => ("systemd", Note::StartsPrograms),
        _ => return None,
    })
}
