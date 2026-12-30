import type { Features } from './en'

export const de: Features = {
  title: 'Alles schon dabei',
  text: 'Alles ist kostenlos und läuft auf deinem eigenen Computer. Die Bilder und Filme zeigen die echte App auf Englisch, beim Bearbeiten des Demokurses, der mit dem Quellcode kommt.',
  contents: 'Auf dieser Seite',
  play: 'Film abspielen',
  pause: 'Film anhalten',
  chapters: [
    {
      id: 'timeline', name: 'Zeitleiste', title: 'Die Zeitleiste läuft auf der Folie, die du bearbeitest',
      text: 'Drück auf Wiedergabe, und die Folie läuft dort, wo du arbeitest, mit Animationen, Ton und Video. Zieh den Abspielkopf an jede beliebige Stelle, verschieb einen Balken, spiel noch einmal ab. Du musst auf kein Vorschaufenster warten.',
      media: [{ name: 'timeline', alt: 'Der Abspielkopf wandert über die Zeitleiste, während die Folie darüber animiert wird, dann wird ein Balken auf einen früheren Start gezogen', caption: 'Abspielkopf ziehen, Schaltfläche früher starten, abspielen.' }],
      items: [
        { name: 'Cuepoints', text: 'Drück C, während die Folie läuft, um einen Moment zu markieren, und richte dann Objekte daran aus.' },
        { name: 'Absatz für Absatz', text: 'Klapp einen Text auf der Zeitleiste auf und gib jedem Absatz seinen eigenen Start.' },
        { name: 'Passend zur Stimme', text: 'Ordne Texte und Aufzählungspunkte den Wörtern der Vertonung zu. Sie erscheinen, wenn sie gesprochen werden.' },
        { name: 'Auch für Ebenen und Master', text: 'Jede Ebene und jeder Folienmaster hat eine eigene Zeitleiste.' },
        { name: 'Mehrere auf einmal', text: 'Wähle mehrere Balken aus und verschieb sie zusammen. Sie rasten an Cuepoints und aneinander ein. Oder lass sie mit einem Schritt nacheinander starten.' },
        { name: 'Passende Länge', text: 'Lass die Folie mit ihrem letzten Objekt oder mit dem Ende der Vertonung aufhören.' },
      ],
    },
    {
      id: 'motion', name: 'Animation', title: 'Sieh den Effekt, bevor du ihn wählst',
      text: 'Fahr mit der Maus über einen Effekt, und das Objekt auf deiner Folie spielt ihn ab. Es gibt 26 Eingangseffekte, die sich alle auch als Ausgang eignen, 12 Effekte zum Betonen und 15 Folienübergänge.',
      media: [
        { name: 'effects', alt: 'Der Mauszeiger wandert über die Eingangseffekte, und die Schaltfläche „Next“ auf der Folie spielt jeden davon ab', caption: 'Die ausgewählte Schaltfläche spielt jeden Effekt ab, über den der Zeiger fährt.' },
        { name: 'path', alt: 'Ein geschwungener Pfad wird von Hand auf die Folie gezeichnet, und ein Stern bewegt sich darauf', caption: 'Zeichne einen Pfad von Hand, und der Stern folgt ihm.' },
      ],
      items: [
        { name: 'Text in Bewegung', text: 'Als Ganzes, Absatz für Absatz oder Buchstabe für Buchstabe.' },
        { name: 'Bewegungspfade', text: 'Dreh das Objekt entlang des Pfads, kehr den Pfad um oder bring es an seinen Ausgangspunkt zurück.' },
        { name: 'Per Trigger', text: 'Starte einen Pfad oder eine Betonung, wenn die Lernenden klicken, antworten oder einen Wert erreichen.' },
        { name: 'Animation übertragen', text: 'Kopiere die Animationen eines Objekts auf andere.' },
        { name: 'Weiche Zustände', text: 'Größe, Drehung, Farbe und Deckkraft gehen sanft von einem Zustand in den nächsten über.' },
      ],
    },
    {
      id: 'interactivity', name: 'Interaktivität', title: 'Logik zum Lesen und Nachfragen',
      text: 'Ein Trigger ist ein Satz: Blende diese Ebene ein, wenn jemand auf jene Karte klickt. Tut einer nicht, was du erwartet hast, zeigt dir das Fenster „Why?“, was ausgeführt und was übersprungen wurde und welcher Wert den Ausschlag gab.',
      media: [
        { name: 'why', alt: 'In der Vorschau werden Karten angeklickt, und das Fenster „Why?“ listet die ausgeführten und die übersprungenen Trigger auf', caption: 'Jeder Klick erklärt, auch die Trigger, die nicht ausgeführt wurden.' },
        { name: 'states', alt: 'Das Fenster „States“ zeigt eine Karte in Ruhe, unter dem Mauszeiger, besucht und ausgewählt', caption: 'Alle Zustände einer Karte nebeneinander.' },
      ],
      items: [
        { name: 'Ebenen', text: 'Feedback, Hinweise und ganze Szenen, die warten, bis ein Trigger sie aufruft.' },
        { name: 'Zustände', text: 'Unter dem Mauszeiger, gedrückt, besucht, ausgewählt und deine eigenen, jeder mit eigenem Text, eigenen Bildern und Farben.' },
        { name: 'Variablen', text: 'Deine eigenen und 44 eingebaute für Punkte, Fortschritt, Zeit und Lernende.' },
        { name: 'Bedingungen', text: 'Ein Trigger läuft nur, wenn sie erfüllt sind. CourseCraft warnt dich vor Logik, die nicht funktionieren kann.' },
        { name: 'Komponenten', text: 'Ändere das Original, und jede Kopie im Kurs zieht mit.' },
      ],
    },
    {
      id: 'insert', name: 'Einfügen', title: 'Fast alles passt auf eine Folie',
      text: 'Beginne mit zwölf Interaktionen, die schon funktionieren, und ändere daran, was du willst. Oder bau deine eigene aus einzelnen Teilen.',
      media: [
        { name: 'interactions', alt: 'Das Fenster „Insert interaction“ mit Tabs, Akkordeon, Wendekarten, Zeitstrahl und acht weiteren', caption: 'Tabs, Wendekarten, Prozessschritte, Entscheidungen im Szenario und mehr, bereit zum Bearbeiten.' },
        { name: 'charts', alt: 'Ein Säulendiagramm auf einer Folie ist ausgewählt, seine Optionen stehen im Bereich „Properties“', caption: 'Sieben Diagrammtypen, mit Daten, die du aus einer Tabelle einfügen kannst.' },
      ],
      items: [
        { name: 'Symbole und Formen', text: '2.171 Symbole, die du nach Namen suchst, und Formen, die du umfärben und umformen kannst.' },
        { name: 'Bilder', text: '18 Rahmen, Zuschnitt, Farbe, Zoom, Leuchten, Spiegelung, weiche Kanten und 3D. EMF- und WMF-Cliparts bleiben scharf.' },
        { name: 'Tabellen', text: 'Neun Stile, die dem Design folgen, mit Rahmen und Schattierung.' },
        { name: 'Steuerelemente', text: 'Schaltflächen, Schieberegler, Drehregler, Hotspots, Marker, Textfelder, Timer und Anzeigen.' },
        { name: 'Von anderswo', text: 'Lottie-Animationen, YouTube, Vimeo, Webseiten und PDF-Dateien.' },
      ],
    },
    {
      id: 'design', name: 'Gestaltung', title: 'Ein Design für den ganzen Kurs',
      text: 'Zeig auf ein Design, und deine Folie trägt es sofort. Wähle es aus, und alle Folien, Diagramme und Schaltflächen ziehen mit.',
      media: [{ name: 'themes', alt: 'Der Mauszeiger wandert über die Designs, und die Folie wechselt jedes Mal die Farben', caption: 'Zeig auf ein Design, und du siehst es auf der Folie, bevor du es anwendest.' }],
      items: [
        { name: 'Folienmaster', text: 'Layouts, Platzhalter und funktionierende Schaltflächen für alle Folien, die sie verwenden.' },
        { name: 'Zwanzig Folienvorlagen', text: 'Titel, Abschnitte, Bilder, Zitate und Schritte, gezeichnet in deinem Design.' },
        { name: 'Designpakete', text: 'Farben, Schriften und Vorlagen in einer Datei, die du weitergeben kannst. Sechs sind dabei.' },
        { name: 'Dein Player', text: 'Wähle Layout, Farben, Menü, Glossar und Beschriftungen, direkt neben einer Live-Vorschau.' },
        { name: 'Jedes Format', text: 'Breitbild, Quadrat, Hochformat oder dein eigenes. Der Inhalt wird für dich angepasst.' },
        { name: 'Kombinierte Effekte', text: 'Mischmodi, unscharfe Hintergründe und mehrere Schatten auf einem Objekt.' },
      ],
    },
    {
      id: 'quiz', name: 'Fragen', title: 'Vierzehn Fragetypen',
      text: 'Schreib eine Frage als Formular oder direkt auf die Folie. Jede Folie, die du schon gestaltet hast, kann zu einer bewerteten Frage werden.',
      media: [{ name: 'questions', alt: 'Eine Multiple-Choice-Frage auf der Folie, mit Antworten, Feedback und Bewertung im Bereich „Question“', caption: 'Die Frage auf der Folie, Antworten und Bewertung daneben.' }],
      items: [
        { name: 'Alle gängigen Typen', text: 'Auswahl, Wahr oder Falsch, Zuordnung, Sequenz, Wortliste, Zahl, Hotspot, Drag-and-drop, Aufsatz und mehr.' },
        { name: 'Fragenpools', text: 'Zieh zufällig einige Fragen, damit kein Versuch dem anderen gleicht.' },
        { name: 'Bewertung', text: 'Punkte pro Frage oder pro Antwort, auch negative. Auch für viele Fragen auf einmal.' },
        { name: 'Feedback', text: 'Pro Frage oder pro Antwort, mit Text, Bildern und Ton.' },
        { name: 'Aus einer Tabelle', text: 'Importiere eine Fragenliste, statt alles abzutippen.' },
        { name: 'Ergebnisse und Zertifikat', text: 'Folien, die die Punktzahl zeigen, und ein Zertifikat für alle, die bestehen.' },
      ],
    },
    {
      id: 'sound', name: 'Ton und Video', title: 'Schneide das Video dort, wo es läuft',
      text: 'Teile einen Clip am Abspielkopf, wähle den Teil aus, den du nicht willst, und entferne ihn. Die Datei auf deiner Festplatte bleibt, wie sie war. Du kannst den Teil also zurückholen.',
      media: [{ name: 'cut', alt: 'Ein Video wird auf der Zeitleiste an zwei Stellen geteilt, der mittlere Teil wird entfernt, und die Folie läuft ohne ihn', caption: 'Zwei Schnitte, ein Klick auf die Mitte, und sie ist weg.' }],
      items: [
        { name: 'Stimmen ohne Cloud', text: 'Mach aus Text eine Vertonung, mit der Kokoro-Stimme oder denen deines Computers. Beides funktioniert offline.' },
        { name: 'Transkription auf deinem Computer', text: 'Aus Sprache wird Text, ohne dass sie deinen Rechner verlässt, sobald das Modell heruntergeladen ist.' },
        { name: 'Untertitel', text: 'Füll sie aus dem Transkript und korrigiere sie dann anhand des Tons.' },
        { name: 'Aufnehmen', text: 'Dein Mikrofon oder deine Webcam, direkt auf die Folie.' },
        { name: 'Fragen im Video', text: 'Halte an einer Stelle an, stell eine Frage und mach weiter, sobald sie beantwortet ist.' },
        { name: 'Hintergrundton', text: 'Musik, die von selbst leiser wird, während die Vertonung spricht.' },
      ],
    },
    {
      id: 'languages', name: 'Sprachen', title: 'Ein Kurs, alle Sprachen',
      text: 'Behalte alle Übersetzungen im selben Kurs. Du siehst jede direkt auf den Folien, und die Lernenden wählen ihre Sprache.',
      media: [{ name: 'translations', alt: 'Das Fenster „Translations“ über einer Folie auf Italienisch, mit den noch nicht übersetzten Texten', caption: 'Die Folie auf Italienisch, mit einer Liste der noch offenen Texte.' }],
      items: [
        { name: 'XLIFF', text: 'Schick die Texte an ein Übersetzungsbüro und hol sie zurück in den Kurs.' },
        { name: 'Mit deiner eigenen KI', text: 'Lass dir vom Anbieter oder lokalen Modell deiner Wahl einen ersten Entwurf geben und überarbeite ihn.' },
        { name: 'Auch der Editor', text: 'Englisch und 26 weitere Sprachen, mit Arabisch und Urdu im Layout von rechts nach links.' },
        { name: 'Die Schaltflächen im Player', text: '„Weiter“, „Absenden“ und alle anderen Wörter im Player, in 29 Sprachen.' },
      ],
    },
    {
      id: 'check', name: 'Prüfung', title: 'Finde das Problem vor den Lernenden',
      text: 'CourseCraft sucht schon beim Arbeiten nach fehlerhafter Logik, fehlenden Medien und Problemen mit der Barrierefreiheit und bringt dich zu jeder Stelle.',
      media: [{ name: 'check', alt: 'Das Fenster „Check course“ mit einer Liste von Hinweisen zur Barrierefreiheit und der jeweiligen Lösung', caption: 'Jeder Hinweis nennt die Richtlinie, um die es geht, und die Lösung.' }],
      items: [
        { name: 'Barrierefreiheit', text: 'Kontrast, Alternativtext, Fokusreihenfolge und mehr, geprüft nach den WCAG. Vieles behebst du mit einem Klick.' },
        { name: 'Kurs testen', text: 'Der Kurs spielt sich selbst durch: Einmal wird bestanden, einmal nicht, einmal abgebrochen und fortgesetzt.' },
        { name: 'LMS-Fenster', text: 'Sieh, was der Kurs einem LMS melden würde, ohne ihn hochzuladen.' },
        { name: 'Kursbericht', text: 'Was du beheben musst, was du dir ansehen solltest und was in Ordnung ist, in einer Datei zum Weitergeben.' },
        { name: 'Jeder Bildschirm', text: 'Vorschau in Desktop-, Tablet- und Smartphone-Größe, hochkant oder quer. Eine Smartphone-Ansicht kann neben der Folie offen bleiben.' },
        { name: 'Für die Durchsicht', text: 'Eine einzige HTML-Datei für alle, die den Kurs prüfen. Sie heften Kommentare an die Folien, und du holst sie zurück in den Kurs.' },
      ],
    },
    {
      id: 'publish', name: 'Veröffentlichen', title: 'Ein Kurs für jedes Ziel',
      text: 'Veröffentliche für ein LMS als SCORM 1.2, SCORM 2004, cmi5, xAPI oder LTI 1.3. Derselbe Kurs wird auch zur Website, zum MP4-Video, zum Word-Dokument oder zur PDF-Datei.',
      media: [
        { name: 'publish', alt: 'Das Fenster „Publish course“ mit Web, Video, Word, PDF und LMS', caption: 'Wähle, wohin der Kurs geht und was als abgeschlossen zählt.' },
        { name: 'player', alt: 'Das Fenster „Player“ mit Layouts und einer Live-Vorschau', caption: 'Wähle den Player für deine Lernenden, direkt neben seiner Live-Vorschau.' },
      ],
      items: [
        { name: 'Abschluss', text: 'Nach gesehenen Folien, Quizergebnis, einer Variablen oder einem Trigger, einzeln oder kombiniert.' },
        { name: 'Fortsetzen', text: 'Lernende können dort weitermachen, wo sie aufgehört haben.' },
        { name: 'Tastatur und Screenreader', text: 'Der Player funktioniert mit beidem.' },
        { name: 'Läuft offline', text: 'Ein veröffentlichter Kurs, der auch ohne Verbindung weiterläuft.' },
        { name: 'Common Cartridge', text: 'Für Lernplattformen, die ganze Kurse importieren.' },
      ],
    },
    {
      id: 'work', name: 'Deine Arbeitsweise', title: 'Schnell von Hand, schneller per Skript',
      text: 'Alles, was der Editor tut, ist ein Befehl mit einem Namen. Tipp ihn ein, lass ihn per Skript über hundert Kurse laufen oder gib ihn einem KI-Agenten.',
      media: [
        { name: 'search', alt: 'Die Befehlssuche mit Folien, Befehlen und Bereichen in einer Liste', caption: 'Ctrl+K findet Befehle, Bereiche und Folien.' },
        { name: 'map', alt: 'Die „Course Map“ mit den Szenen des Kurses und ihren Folien', caption: 'Die „Course Map“ zeigt jede Szene und wohin jede Folie führt.' },
      ],
      items: [
        { name: 'Importieren', text: 'PowerPoint, Word und SCORM-Pakete werden zu Folien, die du bearbeiten kannst.' },
        { name: 'Git', text: 'Behalte einen Kurs als Ordner mit Text und Medien und lies die Änderungen in klaren Worten.' },
        { name: 'Kommandozeile und MCP', text: 'Bauen, prüfen, testen und veröffentlichen, ohne den Editor zu öffnen.' },
        { name: 'Deine eigene KI oder keine', text: 'Standardmäßig aus. Verbinde einen Anbieter deiner Wahl oder ein Modell auf deinem Computer.' },
        { name: 'Versionsverlauf', text: 'Frühere Speicherstände bleiben erhalten, und das automatische Speichern rührt deine Datei nie an.' },
        { name: 'Geführte Lektionen', text: 'Vier kurze Lektionen direkt im Editor: eine Folie, ein Quiz, eine Ebene, das Veröffentlichen.' },
      ],
    },
  ],
  compare: {
    name: 'Vergleich',
    title: 'Neben den Alternativen',
    text: 'Wir haben die öffentliche Dokumentation der bekanntesten Tools gelesen und sie nach Art gruppiert. Der letzte Teil der Tabelle zeigt, was sie haben und CourseCraft vorerst nicht.',
    feature: 'Funktion',
    columns: ['CourseCraft', 'Kostenpflichtige Desktop-Tools', 'Online-Tools', 'Andere Open-Source-Tools'],
    verdicts: { yes: 'Ja', most: 'Die meisten', some: 'Einige', no: 'Nein', unknown: 'Nichts gefunden' },
    groups: {
      own: {
        title: 'Gehört dir',
        rows: { free: 'Kostenlos, ohne Abo', systems: 'Eine Desktop-App für macOS, Windows und Linux', offline: 'Kurse offline erstellen', file: 'Projekte in einem offenen Textformat' },
      },
      build: {
        title: 'Folien bauen',
        rows: {
          timeline: 'Eine Zeitleiste, die auf der Folie läuft', split: 'Clips auf der Zeitleiste der Folie teilen und schneiden', logic: 'Ebenen, Zustände, Variablen und Trigger', why: 'Eine Erklärung, warum ein Trigger nicht ausgeführt wurde',
          effects: 'Effekte für Eingang, Ausgang und Betonung', paths: 'Bewegungspfade', charts: 'Diagramme mit bearbeitbaren Daten', banks: 'Fragenpools', linked: 'Komponenten, deren Kopien dem Original folgen',
        },
      },
      speak: {
        title: 'Stimme, Sprachen und Barrierefreiheit',
        rows: {
          narration: 'Vertonung aus Text', offlineVoice: 'Vertonung aus Text, offline', captions: 'Untertitel aus Sprache', transcription: 'Transkription auf dem eigenen Computer',
          languages: 'Mehrere Sprachen in einem Kurs', xliff: 'Übersetzung mit XLIFF-Dateien', accessibility: 'Prüfung der Barrierefreiheit',
        },
      },
      publish: {
        title: 'Veröffentlichen',
        rows: {
          scorm: 'SCORM', xapi: 'xAPI', cmi5: 'cmi5', lti: 'LTI', video: 'MP4-Video', paper: 'Word oder PDF', back: 'Aus einem SCORM-Paket wieder bearbeitbare Folien machen',
        },
      },
      automate: {
        title: 'Automatisierung und KI',
        rows: { script: 'Kommandozeile oder API', agent: 'Kurse von KI-Agenten bearbeiten lassen, über MCP', model: 'Eigener KI-Anbieter oder lokales Modell' },
      },
      missing: {
        title: 'Was CourseCraft vorerst nicht hat',
        rows: {
          stock: 'Eine Bibliothek mit Bildern und Figuren', recording: 'Bildschirmaufnahme und Softwaresimulationen', panorama: '360°-Bilder', review: 'Online-Durchsicht über einen gehosteten Dienst', together: 'Mehrere Autoren gleichzeitig in einem Kurs', support: 'Kostenpflichtiger Support',
        },
      },
    },
    note: 'Stand: Dezember 2026. „Die meisten“ und „Einige“ zählen die Tools der Gruppe, ein einzelnes kann also mehr oder weniger können als die Gruppe. „Nichts gefunden“ heißt, dass ihre Dokumentation es nicht erwähnt, nicht, dass es unmöglich ist. CourseCraft ist junge Software und noch nicht für kommerzielle LMS zertifiziert.',
    correct: 'Sag uns, wenn etwas nicht stimmt',
  },
}
