import QtQuick
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

FormCard.AboutPage {
    id: page

    aboutData: ({
        displayName: "Perch",
        productName: "perch",
        componentName: "perch",
        shortDescription: qsTr("A desktop client for the Frigate NVR"),
        homepage: "https://github.com/johnmerchant/perch",
        bugAddress: "https://github.com/johnmerchant/perch/issues",
        version: Qt.application.version || "0.1.0",
        otherText: App.client.version ? qsTr("Connected to Frigate %1").arg(App.client.version) : "",
        // From git (tools/contributors.sh), built in.
        authors: App.client.aboutPeople(qsTr("Author"), qsTr("Contributor")),
        credits: [],
        translators: [],
        licenses: [{ name: "GNU General Public License v3 or later", text: App.client.licenseText(), spdx: "GPL-3.0-or-later" }],
        copyrightStatement: "© 2026 John Merchant",
        desktopFileName: "dev.johnmerchant.Perch"
    })
}
