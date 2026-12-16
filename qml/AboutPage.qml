import QtQuick
import org.kde.kirigamiaddons.formcard as FormCard
import org.perch

FormCard.AboutPage {
    aboutData: ({
        displayName: "Perch",
        productName: "perch",
        componentName: "perch",
        shortDescription: qsTr("A desktop client for the Frigate NVR"),
        homepage: "",
        bugAddress: "",
        version: Qt.application.version || "0.1.0",
        otherText: App.client.version ? qsTr("Connected to Frigate %1").arg(App.client.version) : "",
        authors: [{ name: "John Merchant", task: qsTr("Author"), emailAddress: "", webAddress: "", avatarUrl: "" }],
        credits: [],
        translators: [],
        licenses: [{ name: "GNU General Public License v3 or later", text: "", spdx: "GPL-3.0-or-later" }],
        copyrightStatement: "© 2026 John Merchant",
        desktopFileName: "org.perch.Perch"
    })
}
