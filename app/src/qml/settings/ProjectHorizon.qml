import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../horizons"

// The horizons a project is attached to: each attachment with its type and
// dates (edit, detach, delete), and "Attach to horizon…" with a horizon
// picker, a type and an optional first day. Projects attached to no horizon
// are tracked as before (Work).
ColumnLayout {
    id: section
    property var win
    property string projectId: ""
    readonly property var attachments: {
        backend.horizons
        backend.horizonDetails
        return projectId !== "" ? backend.attachmentsFor(projectId) : []
    }
    readonly property var openAttachments: attachments.filter(a => a.left_on === null || a.left_on === undefined)
    readonly property var leftAttachments: attachments.filter(a => a.left_on !== null && a.left_on !== undefined)
    // Horizons this project can join: not ended, without an open span of it.
    readonly property var choices: (backend.horizons || []).filter(function(h) {
        return !h.ended_on && !section.openAttachments.some(a => String(a.horizon_id) === String(h.id))
    })
    property bool attaching: false
    property bool showLeft: false
    property bool saving: false
    property string errorText: ""
    property string horizonId: ""
    property string kind: "growth"
    readonly property var kinds: [
        { id: "growth", name: qsTr("Growth") }, { id: "maintenance", name: qsTr("Maintenance") },
        { id: "process", name: qsTr("Process") }, { id: "limit", name: qsTr("Limit") }
    ]
    spacing: 8

    function startAttach() {
        horizonId = choices.length ? String(choices[0].id) : ""
        kind = "growth"
        fromField.text = ""
        errorText = ""
        attaching = true
    }
    function attach() {
        if (!horizonId || saving) return
        errorText = ""
        saving = true
        backend.attachProject(horizonId, projectId, kind, fromField.empty ? "" : fromField.day)
    }
    function horizonLabel(a) {
        var h = a.horizon || {}
        var when = h.ended_on ? qsTr("ended") : h.day ? qsTr("Day %1").arg(h.day)
            : h.starts_in ? qsTr("starts in %1 d").arg(h.starts_in) : ""
        return String(h.name || "") + (when ? "  ·  " + when : "")
    }
    onProjectIdChanged: { attaching = false; showLeft = false; errorText = "" }
    Component.onCompleted: backend.loadHorizons()
    Connections {
        target: backend
        function onHorizonWriteFinished(kind, ok, message) {
            if (kind !== "attach" || !section.saving) return
            section.saving = false
            if (ok) section.attaching = false
            else section.errorText = message
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 10
        Label {
            text: qsTr("Horizons")
            color: section.win.muted
            font.pixelSize: 13
        }
        Item { Layout.fillWidth: true }
        AppButton {
            objectName: "projectAttachHorizon"
            visible: !section.attaching
            win: section.win
            implicitHeight: 32
            text: qsTr("Attach to horizon…")
            onClicked: section.startAttach()
        }
        AppButton {
            objectName: "projectOpenHorizons"
            win: section.win
            implicitHeight: 32
            text: qsTr("Horizons page")
            onClicked: section.win.showPage("horizons")
        }
    }
    Label {
        objectName: "projectHorizonNone"
        visible: section.openAttachments.length === 0 && !section.attaching
        Layout.fillWidth: true
        text: (backend.horizons || []).length === 0
            ? qsTr("No horizon yet. Create one on the Horizons page, then attach this project to count its work toward it.")
            : qsTr("Not attached to any horizon: its work is tracked but does not colour the day.")
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: section.win.muted
        font.pixelSize: 13
    }
    Repeater {
        model: section.openAttachments
        AttachmentRow {
            required property var modelData
            win: section.win
            member: modelData
            label: section.horizonLabel(modelData)
            dotColor: section.win.muted
        }
    }

    // Attach: horizon, type and the first attached day (default today).
    ColumnLayout {
        visible: section.attaching
        Layout.fillWidth: true
        spacing: 8
        Label {
            visible: section.choices.length === 0
            Layout.fillWidth: true
            text: qsTr("No other running horizon to attach to.")
            textFormat: Text.PlainText
            color: section.win.muted
            font.pixelSize: 13
        }
        Flow {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: section.choices
                ChoiceChip {
                    required property var modelData
                    objectName: "projectAttachChoice_" + modelData.id
                    win: section.win
                    implicitHeight: 32
                    text: modelData.name
                    selected: section.horizonId === String(modelData.id)
                    onClicked: section.horizonId = String(modelData.id)
                }
            }
        }
        RowLayout {
            spacing: 6
            Repeater {
                model: section.kinds
                ChoiceChip {
                    required property var modelData
                    objectName: "projectAttachKind_" + modelData.id
                    win: section.win
                    implicitHeight: 32
                    text: modelData.name
                    selected: section.kind === modelData.id
                    onClicked: section.kind = modelData.id
                }
            }
            Label { text: qsTr("from"); color: section.win.muted; font.pixelSize: 13; Layout.leftMargin: 8 }
            DayField {
                id: fromField
                objectName: "projectAttachFrom"
                Layout.preferredWidth: 140
                placeholderText: qsTr("today")
            }
        }
        RowLayout {
            spacing: 8
            AppButton {
                objectName: "projectAttachSave"
                win: section.win
                primary: true
                enabled: !section.saving && section.horizonId !== "" && (fromField.empty || fromField.valid)
                text: qsTr("Attach")
                onClicked: section.attach()
            }
            AppButton {
                win: section.win
                text: qsTr("Cancel")
                onClicked: section.attaching = false
            }
        }
    }

    AppButton {
        objectName: "projectShowLeftAttachments"
        visible: section.leftAttachments.length > 0
        win: section.win
        implicitHeight: 30
        text: (section.showLeft ? "▾ " : "▸ ") + qsTr("Earlier attachments (%1)").arg(section.leftAttachments.length)
        onClicked: section.showLeft = !section.showLeft
    }
    Repeater {
        model: section.showLeft ? section.leftAttachments : []
        AttachmentRow {
            required property var modelData
            win: section.win
            member: modelData
            label: section.horizonLabel(modelData)
            dotColor: section.win.muted
        }
    }

    Label {
        visible: section.errorText !== ""
        Layout.fillWidth: true
        text: section.errorText
        textFormat: Text.PlainText
        color: "#b5574a"
        wrapMode: Text.WordWrap
    }
}
