import type { Features } from './en'

export const it: Features = {
  title: 'Tutto quello che c’è dentro',
  text: 'È tutto gratis e funziona sul tuo computer. Immagini e filmati mostrano l’app vera, in inglese, mentre modifica il corso dimostrativo che trovi insieme al codice.',
  contents: 'In questa pagina',
  play: 'Avvia il filmato',
  pause: 'Metti in pausa il filmato',
  chapters: [
    {
      id: 'timeline', name: 'Timeline', title: 'La timeline scorre sulla slide che stai modificando',
      text: 'Premi play e la slide parte lì dove lavori, con animazioni, audio e video. Trascina la testina per vedere un istante preciso, sposta una barra, fai ripartire. Non c’è un’anteprima da aspettare.',
      media: [{ name: 'timeline', alt: 'La testina scorre sulla timeline mentre la slide si anima, poi una barra viene trascinata verso l’inizio', caption: 'Trascini la testina, anticipi il pulsante, premi play.' }],
      items: [
        { name: 'Punti di riferimento', text: 'Premi C mentre la slide scorre per segnare un momento, poi allinea gli oggetti a quel punto.' },
        { name: 'Paragrafo per paragrafo', text: 'Apri un testo sulla timeline e dai a ogni paragrafo il suo inizio.' },
        { name: 'A tempo con la voce', text: 'Abbina testi ed elenchi alle parole della narrazione: compaiono quando vengono pronunciati.' },
        { name: 'Anche livelli e schemi', text: 'Ogni livello e ogni schema diapositiva ha la sua timeline.' },
        { name: 'Più barre insieme', text: 'Selezionale e spostale in un colpo solo. Si agganciano ai punti di riferimento e tra loro. Oppure falle partire una dopo l’altra in un solo passaggio.' },
        { name: 'Durata su misura', text: 'La slide può finire con l’ultimo oggetto o con la fine della narrazione.' },
      ],
    },
    {
      id: 'motion', name: 'Animazioni', title: 'Vedi l’effetto prima di sceglierlo',
      text: 'Passa sopra un effetto e l’oggetto sulla slide lo esegue. Ci sono 26 modi per entrare, validi anche per uscire, 12 per attirare l’attenzione e 15 transizioni tra le slide.',
      media: [
        { name: 'effects', alt: 'Il puntatore passa sugli effetti di entrata e il pulsante Next sulla slide li esegue uno a uno', caption: 'Il pulsante selezionato esegue ogni effetto al passaggio del puntatore.' },
        { name: 'path', alt: 'Un percorso curvo viene disegnato a mano sulla slide e una stella lo segue', caption: 'Disegni un percorso a mano e la stella lo segue.' },
      ],
      items: [
        { name: 'Testi animati', text: 'Tutti insieme, un paragrafo alla volta o lettera per lettera.' },
        { name: 'Percorsi', text: 'Orienta l’oggetto lungo il percorso, invertilo o fallo tornare al punto di partenza.' },
        { name: 'Con un trigger', text: 'Un percorso o un’enfasi possono partire da un clic, da una risposta o dal valore di una variabile.' },
        { name: 'Copia animazione', text: 'Porta le animazioni di un oggetto su altri oggetti.' },
        { name: 'Stati graduali', text: 'Dimensione, rotazione, colore e opacità passano con dolcezza da uno stato all’altro.' },
      ],
    },
    {
      id: 'interactivity', name: 'Interattività', title: 'Una logica che si legge e si spiega',
      text: 'Un trigger è una frase: mostra questo livello quando chi studia fa clic su quella scheda. Se qualcosa non va come pensavi, il pannello Why? elenca cosa è scattato, cosa è stato saltato e per quale valore.',
      media: [
        { name: 'why', alt: 'Nell’anteprima si fa clic sulle schede e il pannello Why? elenca i trigger scattati e quelli saltati', caption: 'Ogni clic spiegato, compresi i trigger che non sono scattati.' },
        { name: 'states', alt: 'Il pannello States mostra una scheda a riposo, al passaggio del mouse, visitata e selezionata', caption: 'Tutti gli stati di una scheda, uno accanto all’altro.' },
      ],
      items: [
        { name: 'Livelli', text: 'Feedback, suggerimenti e scene intere che aspettano di essere chiamati da un trigger.' },
        { name: 'Stati', text: 'Al passaggio, premuto, visitato, selezionato e quelli che crei tu, ognuno con testi, immagini e colori suoi.' },
        { name: 'Variabili', text: 'Le tue, più 44 già pronte per punteggi, avanzamento, tempo e dati di chi studia.' },
        { name: 'Condizioni', text: 'Un trigger scatta solo quando sono vere. CourseCraft ti avvisa se la logica non può funzionare.' },
        { name: 'Componenti', text: 'Cambi l’originale e tutte le copie nel corso lo seguono.' },
      ],
    },
    {
      id: 'insert', name: 'Inserimento', title: 'Metti quasi tutto su una slide',
      text: 'Parti da dodici interazioni già funzionanti e cambiale come vuoi, oppure costruisci la tua pezzo per pezzo.',
      media: [
        { name: 'interactions', alt: 'La finestra Insert interaction con schede, accordion, flip card, linea del tempo e altre otto interazioni', caption: 'Schede, flip card, passaggi, scelte in uno scenario e altro, pronti da modificare.' },
        { name: 'charts', alt: 'Un grafico a colonne selezionato su una slide, con le sue opzioni nel pannello Properties', caption: 'Sette tipi di grafico, con dati che puoi incollare da un foglio di calcolo.' },
      ],
      items: [
        { name: 'Icone e forme', text: '2.171 icone da cercare per nome e forme da ricolorare e modificare.' },
        { name: 'Immagini', text: '18 cornici, ritaglio, colori, zoom, bagliore, riflesso, bordi sfumati e 3D. Le clip art EMF e WMF restano nitide.' },
        { name: 'Tabelle', text: 'Nove stili che seguono il tema, con bordi e sfondi.' },
        { name: 'Controlli', text: 'Pulsanti, slider, manopole, hotspot, marker, campi di testo, timer e indicatori.' },
        { name: 'Da fuori', text: 'Animazioni Lottie, YouTube, Vimeo, pagine web e file PDF.' },
      ],
    },
    {
      id: 'design', name: 'Design', title: 'Un tema per tutto il corso',
      text: 'Passa sopra un tema e la slide lo indossa subito. Sceglilo e lo seguono tutte le slide, i grafici e i pulsanti.',
      media: [{ name: 'themes', alt: 'Il puntatore passa sui temi e la slide cambia colori ogni volta', caption: 'Il tema si vede sulla slide prima di applicarlo.' }],
      items: [
        { name: 'Schemi diapositiva', text: 'Layout, segnaposto e pulsanti funzionanti, validi per tutte le slide che li usano.' },
        { name: 'Venti modelli di slide', text: 'Titoli, sezioni, immagini, citazioni e passaggi, disegnati con il tuo tema.' },
        { name: 'Pacchetti tema', text: 'Colori, font e modelli in un file da condividere. Sei sono già inclusi.' },
        { name: 'Il tuo player', text: 'Scegli layout, colori, menu, glossario ed etichette accanto a un’anteprima dal vivo.' },
        { name: 'Ogni formato', text: 'Panoramico, quadrato, verticale o su misura. I contenuti si adattano da soli.' },
        { name: 'Effetti sovrapposti', text: 'Metodi di fusione, sfondi sfocati e più ombre sullo stesso oggetto.' },
      ],
    },
    {
      id: 'quiz', name: 'Domande', title: 'Quattordici tipi di domanda',
      text: 'Scrivi la domanda in un modulo o direttamente sulla slide. Anche una slide già disegnata può diventare una domanda valutata.',
      media: [{ name: 'questions', alt: 'Una domanda a scelta multipla sulla slide, con risposte, feedback e punteggio nel pannello Question', caption: 'La domanda sulla slide, con risposte e punteggio di fianco.' }],
      items: [
        { name: 'I tipi che servono', text: 'Scelta, vero o falso, abbinamento, sequenza, banca di parole, numerica, hotspot, trascinamento, testo libero e altri.' },
        { name: 'Banche di domande', text: 'Estrai alcune domande a caso, così ogni tentativo è diverso.' },
        { name: 'Punteggio', text: 'Punti per domanda o per singola risposta, anche negativi. Anche su tante domande insieme.' },
        { name: 'Feedback', text: 'Per domanda o per risposta, con testo, immagini e audio.' },
        { name: 'Da un foglio di calcolo', text: 'Importa un elenco di domande invece di riscriverle.' },
        { name: 'Risultati e attestato', text: 'Slide con il punteggio e un attestato per chi supera il corso.' },
      ],
    },
    {
      id: 'sound', name: 'Audio e video', title: 'Taglia il video dove lo vedi',
      text: 'Dividi una clip alla testina, scegli la parte che non vuoi e toglila. Il file sul disco resta com’era, quindi puoi rimetterla quando vuoi.',
      media: [{ name: 'cut', alt: 'Un video viene diviso in due punti sulla timeline, la parte centrale viene tolta e la slide riparte senza', caption: 'Due tagli, un clic sulla parte centrale, e non c’è più.' }],
      items: [
        { name: 'Voci senza cloud', text: 'Trasforma il testo in narrazione con la voce Kokoro o con quelle del tuo computer. Funzionano offline.' },
        { name: 'Trascrizione sul tuo computer', text: 'Il parlato diventa testo senza uscire dal tuo computer, una volta scaricato il modello.' },
        { name: 'Sottotitoli', text: 'Riempili con la trascrizione, poi correggili ascoltando l’audio.' },
        { name: 'Registrazione', text: 'Dal microfono o dalla webcam direttamente sulla slide.' },
        { name: 'Domande dentro un video', text: 'Il video si ferma, fa la domanda e riprende dopo la risposta.' },
        { name: 'Sottofondo', text: 'Una musica che si abbassa da sola mentre parla la narrazione.' },
      ],
    },
    {
      id: 'languages', name: 'Lingue', title: 'Un solo corso, tutte le lingue',
      text: 'Tieni le traduzioni nello stesso corso. Le vedi direttamente sulle slide e chi studia sceglie la sua.',
      media: [{ name: 'translations', alt: 'La finestra Translations sopra una slide in italiano, con i testi ancora da tradurre', caption: 'La slide in italiano e l’elenco di quello che manca.' }],
      items: [
        { name: 'XLIFF', text: 'Manda i testi a un traduttore e riportali nel corso.' },
        { name: 'Con la tua AI', text: 'Fatti dare una prima bozza dal fornitore o dal modello locale che hai scelto, poi rivedila.' },
        { name: 'Anche l’editor', text: 'Inglese e altre 26 lingue, italiano compreso. Arabo e urdu hanno l’interfaccia da destra a sinistra.' },
        { name: 'I pulsanti di chi impara', text: 'Avanti, Invia e tutte le altre parole del player, in 29 lingue.' },
      ],
    },
    {
      id: 'check', name: 'Controlli', title: 'Trova il problema prima di chi studia',
      text: 'Mentre lavori CourseCraft cerca logica che non funziona, file mancanti e problemi di accessibilità, e ti porta su ognuno.',
      media: [{ name: 'check', alt: 'La finestra Check course con l’elenco delle note di accessibilità e come risolverle', caption: 'Ogni nota indica la linea guida e come rispettarla.' }],
      items: [
        { name: 'Accessibilità', text: 'Contrasto, testi alternativi, ordine di lettura e altro, secondo le WCAG. Molti problemi si correggono con un clic.' },
        { name: 'Prova del corso', text: 'Il corso si gioca da solo: uno studente passa, uno no, uno esce e ritorna.' },
        { name: 'Pannello LMS', text: 'Guarda cosa direbbe il corso a un LMS, senza caricarlo.' },
        { name: 'Rapporto sul corso', text: 'Cosa correggere, cosa guardare e cosa va bene, in un file da condividere.' },
        { name: 'Ogni schermo', text: 'Anteprima su computer, tablet e telefono, in verticale o in orizzontale. Una vista telefono può restare aperta accanto alla diapositiva.' },
        { name: 'Per la revisione', text: 'Un file HTML per chi rivede. I commenti si appuntano sulle slide e tornano nel tuo corso.' },
      ],
    },
    {
      id: 'publish', name: 'Pubblicazione', title: 'Un corso, ovunque debba arrivare',
      text: 'Per un LMS scegli SCORM 1.2, SCORM 2004, cmi5, xAPI o LTI 1.3. Lo stesso corso diventa anche un sito, un video MP4, un documento Word o un PDF.',
      media: [
        { name: 'publish', alt: 'La finestra Publish course con web, video, Word, PDF e LMS', caption: 'Scegli dove va e quando vale come completato.' },
        { name: 'player', alt: 'La finestra Player con i layout e un’anteprima dal vivo', caption: 'Scegli il player per chi studia, con l’anteprima accanto.' },
      ],
      items: [
        { name: 'Completamento', text: 'In base a slide viste, risultato del quiz, una variabile o un trigger, da soli o insieme.' },
        { name: 'Ripresa', text: 'Chi studia può ripartire da dove si era fermato.' },
        { name: 'Tastiera e screen reader', text: 'Il player funziona con entrambi.' },
        { name: 'Senza connessione', text: 'Un corso pubblicato che continua anche offline.' },
        { name: 'Common Cartridge', text: 'Per le piattaforme che importano corsi interi.' },
      ],
    },
    {
      id: 'work', name: 'Modo di lavorare', title: 'Veloce a mano, di più con uno script',
      text: 'Tutto quello che fa l’editor è un comando con un nome. Cercalo, ripetilo su cento corsi con uno script o affidalo a un agente AI.',
      media: [
        { name: 'search', alt: 'La ricerca dei comandi con slide, comandi e pannelli in un solo elenco', caption: 'Ctrl+K trova comandi, pannelli e slide.' },
        { name: 'map', alt: 'La Course Map con le scene del corso e le loro slide', caption: 'La Course Map mostra le scene e dove porta ogni slide.' },
      ],
      items: [
        { name: 'Importazione', text: 'PowerPoint, Word e pacchetti SCORM diventano slide da modificare.' },
        { name: 'Git', text: 'Tieni il corso come cartella di testo e media e leggi le modifiche in parole semplici.' },
        { name: 'Riga di comando e MCP', text: 'Crea, controlla, prova e pubblica senza aprire l’editor.' },
        { name: 'La tua AI, o nessuna', text: 'È spenta in partenza. Collega un fornitore a tua scelta o un modello sul tuo computer.' },
        { name: 'Cronologia versioni', text: 'I salvataggi precedenti restano e quello automatico non tocca mai il tuo file.' },
        { name: 'Lezioni guidate', text: 'Quattro brevi lezioni nell’editor: una diapositiva, un quiz, un livello, la pubblicazione.' },
      ],
    },
  ],
  compare: {
    name: 'Confronto',
    title: 'Accanto alle alternative',
    text: 'Abbiamo letto la documentazione pubblica degli strumenti più conosciuti e li abbiamo raggruppati per tipo. L’ultima parte della tabella è quello che loro hanno e CourseCraft per ora no.',
    feature: 'Funzionalità',
    columns: ['CourseCraft', 'Programmi a pagamento', 'Strumenti online', 'Altri open source'],
    verdicts: { yes: 'Sì', most: 'Quasi tutti', some: 'Alcuni', no: 'No', unknown: 'Non trovato' },
    groups: {
      own: {
        title: 'Resta tuo',
        rows: { free: 'Gratis, senza abbonamento', systems: 'Un’app per macOS, Windows e Linux', offline: 'Creare corsi offline', file: 'Progetti in un formato di testo aperto' },
      },
      build: {
        title: 'Costruire le slide',
        rows: {
          timeline: 'Una timeline che scorre sulla slide', split: 'Dividere e tagliare le clip sulla timeline della slide', logic: 'Livelli, stati, variabili e trigger', why: 'La spiegazione di un trigger che non è scattato',
          effects: 'Effetti di entrata, uscita ed enfasi', paths: 'Percorsi di animazione', charts: 'Grafici con dati modificabili', banks: 'Banche di domande', linked: 'Componenti con copie che seguono l’originale',
        },
      },
      speak: {
        title: 'Voce, lingue e accessibilità',
        rows: {
          narration: 'Narrazione dal testo', offlineVoice: 'Narrazione dal testo, offline', captions: 'Sottotitoli dal parlato', transcription: 'Trascrizione sul tuo computer',
          languages: 'Più lingue in un solo corso', xliff: 'Traduzione con file XLIFF', accessibility: 'Controllo dell’accessibilità',
        },
      },
      publish: {
        title: 'Pubblicazione',
        rows: {
          scorm: 'SCORM', xapi: 'xAPI', cmi5: 'cmi5', lti: 'LTI', video: 'Video MP4', paper: 'Word o PDF', back: 'Da pacchetto SCORM a slide modificabili',
        },
      },
      automate: {
        title: 'Automazione e AI',
        rows: { script: 'Riga di comando o API', agent: 'Agenti AI che modificano il corso, con MCP', model: 'Un fornitore AI a tua scelta o un modello locale' },
      },
      missing: {
        title: 'Quello che per ora CourseCraft non ha',
        rows: {
          stock: 'Una raccolta di immagini e personaggi', recording: 'Registrazione dello schermo e simulazioni software', panorama: 'Immagini a 360°', review: 'Revisione online su un servizio ospitato', together: 'Più autori nello stesso corso insieme', support: 'Assistenza a pagamento',
        },
      },
    },
    note: 'Verificato a dicembre 2026. “Quasi tutti” e “Alcuni” contano gli strumenti del gruppo: uno di loro può fare più o meno degli altri. “Non trovato” significa che la loro documentazione non ne parla, non che sia impossibile. CourseCraft è un software giovane e non è ancora certificato con gli LMS commerciali.',
    correct: 'Segnala un errore',
  },
}
