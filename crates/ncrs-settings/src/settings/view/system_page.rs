use super::*;
use ncrs_config::system_monitor::{
    DriveColumn, NetworkUnit, Playful, RecordHistory, RefreshEvery, StatusStyle, StatusValue,
    SystemSettings, TaskSort, Visibility,
};

pub fn system_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let current = view.state.system_settings();
    let with = |edit: &dyn Fn(&mut SystemSettings)| {
        let mut next = current.clone();
        edit(&mut next);
        change(SettingChange::System(next))
    };
    let records = current.record_history == RecordHistory::On;
    let plays = current.playful == Playful::On;
    let mut rows = vec![
        listed(view.switch_row(
            Msg::MonitorRecordHistory,
            Some(Msg::MonitorRecordHistoryNote),
            records,
            with(&|next| {
                next.record_history = if records {
                    RecordHistory::Off
                } else {
                    RecordHistory::On
                };
            }),
        )),
        listed(view.switch_row(
            Msg::MonitorPlayful,
            Some(Msg::MonitorPlayfulNote),
            plays,
            with(&|next| next.playful = if plays { Playful::Off } else { Playful::On }),
        )),
        listed(view.choice_row(
            Msg::SettingsRowSystemRefresh,
            None,
            RefreshEvery::ALL,
            current.refresh,
            |choice| view.own(refresh_label(choice)),
            |choice| with(&|next| next.refresh = choice),
        )),
        listed(view.choice_row(
            Msg::SettingsRowSystemSort,
            None,
            TaskSort::ALL,
            current.sort,
            |choice| view.own(sort_label(choice)),
            |choice| with(&|next| next.sort = choice),
        )),
        listed(view.choice_row(
            Msg::SettingsRowSystemNetworkUnit,
            None,
            NetworkUnit::ALL,
            current.network_unit,
            |choice| view.own(unit_label(choice)),
            |choice| with(&|next| next.network_unit = choice),
        )),
        listed(view.choice_row(
            Msg::SettingsRowSystemDriveColumn,
            None,
            DriveColumn::ALL,
            current.drive_column,
            |choice| view.own(drive_label(choice)),
            |choice| with(&|next| next.drive_column = choice),
        )),
    ];
    rows.extend(
        StatusValue::ALL
            .iter()
            .filter(|value| value.available())
            .map(|&value| {
                let on = current.status_values.contains(&value);
                listed(view.switch_row(
                    status_value_label(value),
                    None,
                    on,
                    change(SettingChange::System(current.toggled(value, !on))),
                ))
            }),
    );
    rows.push(listed(view.choice_row(
        Msg::SettingsRowSystemStatusStyle,
        None,
        StatusStyle::ALL,
        current.status_style,
        |choice| view.own(style_label(choice)),
        |choice| with(&|next| next.status_style = choice),
    )));
    rows.push(listed(view.choice_row(
        Msg::SettingsRowSystemSystemVolumes,
        None,
        Visibility::ALL,
        current.system_volumes,
        |choice| view.own(visibility_label(choice)),
        |choice| with(&|next| next.system_volumes = choice),
    )));
    vec![untitled(rows)]
}

fn refresh_label(every: RefreshEvery) -> Msg {
    match every {
        RefreshEvery::OneSecond => Msg::SettingsSystemOneSecond,
        RefreshEvery::TwoSeconds => Msg::SettingsSystemTwoSeconds,
        RefreshEvery::FiveSeconds => Msg::SettingsSystemFiveSeconds,
    }
}

fn sort_label(sort: TaskSort) -> Msg {
    match sort {
        TaskSort::Cpu => Msg::SettingsSystemSortCpu,
        TaskSort::Memory => Msg::SettingsSystemSortMemory,
        TaskSort::Time => Msg::SettingsSystemSortTime,
    }
}

fn unit_label(unit: NetworkUnit) -> Msg {
    match unit {
        NetworkUnit::Bytes => Msg::SettingsSystemUnitBytes,
        NetworkUnit::Bits => Msg::SettingsSystemUnitBits,
    }
}

fn drive_label(column: DriveColumn) -> Msg {
    match column {
        DriveColumn::Used => Msg::SettingsSystemDriveUsed,
        DriveColumn::Free => Msg::SettingsSystemDriveFree,
    }
}

fn style_label(style: StatusStyle) -> Msg {
    match style {
        StatusStyle::Number => Msg::SettingsSystemStyleNumber,
        StatusStyle::Symbol => Msg::SettingsSystemStyleSymbol,
    }
}

fn visibility_label(shown: Visibility) -> Msg {
    match shown {
        Visibility::Hide => Msg::SettingsSystemHide,
        Visibility::Show => Msg::SettingsSystemShow,
    }
}

fn status_value_label(value: StatusValue) -> Msg {
    match value {
        StatusValue::Cpu => Msg::SettingsRowSystemStatusCpu,
        StatusValue::Memory => Msg::SettingsRowSystemStatusMemory,
        StatusValue::Swap => Msg::SettingsRowSystemStatusSwap,
        StatusValue::Load => Msg::SettingsRowSystemStatusLoad,
        StatusValue::Network => Msg::SettingsRowSystemStatusNetwork,
    }
}
