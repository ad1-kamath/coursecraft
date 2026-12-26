# Analisi della UI dell'editor, 25 dicembre 2026

**Versione:** 0.20.0, commit `64d3e079`, build release Linux.

**Metodo.** Editor usato davvero con mouse e tastiera, partendo da una configurazione vuota:
corso nuovo, titolo, pulsante, trigger, layer, stati, animazione, tabella, domanda, anteprima e
finestra Publish. Poi un corso di esempio da 35 slide. Finestre 1920×1080, 1560×975 e 1366×768,
tema scuro e chiaro. Il confronto usa nove video di Storyline, visti come fotogrammi
campionati e senza audio.

**Non provato:** pubblicazione fino in fondo, registrazione audio/video, funzioni AI, spostamento
dei pannelli, Windows e macOS, utenti reali.

## Giudizio

Le funzioni ci sono. Manca una gerarchia. Tre cause spiegano quasi tutto:

1. **Tutto ha lo stesso peso.** Comandi rari stanno accanto a quelli quotidiani, e quelli spenti
   restano in vista.
2. **La stessa cosa sta in più posti.** Layer, zoom, anteprima, formattazione e durata hanno
   da due a quattro controlli ciascuno.
3. **Mancano le rifiniture.** Glifi assenti, testi tagliati, caselle invisibili. Danno l'idea di
   prodotto non finito anche dove la funzione è buona.

## Cosa fa meglio Storyline

- **Trigger e layer sempre visibili a destra**, a tutta altezza. Ogni trigger ha due righe:
  azione sopra, evento sotto. Si legge intero.
- **La formattazione sta nel ribbon**, quindi la colonna destra resta libera per l'interattività.
- **La scheda contestuale appare ma non ruba il posto a Home** quando si scrive.
- **La vista mappa cambia lo spazio di lavoro**: spariscono timeline ed elenco slide.
- **Le azioni dei trigger sono raggruppate** (Common, Media, Project, More).
- **Il pannello in basso si riduce a una riga** con un clic.

Non è migliore in tutto: anche il suo ribbon è denso, e a parità di finestra la slide non è più
grande della nostra.

## A. Difetti da correggere subito

| # | Problema | Dove | Correzione |
|---|---|---|---|
| A1 | **Slides › Question › Multiple choice mette la domanda sopra la slide corrente.** Prompt, risposte e Submit coprono il contenuto; si aggiungono due layer. Nessun avviso. | `toolbar.rs`, `insert_question` | Creare una slide nuova dopo la corrente. Per usare la slide attuale esiste già Convert to Custom Question |
| A2 | **Rettangoli al posto dei simboli**: "Replay ▾" nell'anteprima, menu di ogni stato, pulsante pedice | `preview.rs:1765`, `states.rs:847`, `shape_text.rs:3549`; anche `question_form.rs` usa ▾ | Icone disegnate, non caratteri. Test che ogni carattere della UI esista nei font inclusi |
| A3 | **Caselle e radio spenti quasi invisibili**: contrasto 1,09:1 (scuro) e 1,08:1 (chiaro). Il minimo WCAG è 3:1 | `design.rs`, `widgets.inactive`: `bg_stroke: NONE` | Aggiungere un bordo. `border_strong` non basta (1,68 e 1,53): serve un colore vicino a `text_tertiary` (5,34 e 4,69) |
| A4 | **Trigger tagliati proprio sull'oggetto**: "Jump to next slide when the user clicks Start…" | pannello Triggers | Due righe per trigger |
| A5 | **Un nuovo trigger senza selezione prende un oggetto a caso**: nella prova il titolo. OK è già attivo | finestra New trigger | Campo vuoto "Scegli un oggetto", OK spento finché manca |
| A6 | **Appear dura 0,1 s nel ribbon e 0,0 s in Properties** | `gallery.rs`, `duration_field` (minimo 100 ms) | Durata spenta per Appear, in entrambi |
| A7 | **Testi sovrapposti o tagliati**: "15" sotto la freccia Grow Font, lente sopra "Built-in (41)", "Dim" e "Hide slide from navigation" fuori bordo, etichette attaccate al bordo sinistro | ribbon, Variables, Layers, Properties, Triggers | Margine unico per i pannelli, larghezze minime, test a 1366×768 |

![Domanda sopra una slide piena](2-domanda-sopra-slide.jpg)
![Glifi mancanti e caselle invisibili](3-glifi-e-caselle.jpg)

## B. Problemi di struttura

### B1. Ribbon

![Tutte le schede](4-ribbon.jpg)

- **19 voci `NotYet` nel codice del ribbon.** Alcune funzioni esistono già altrove: Question Banks,
  Quick Styles e Hyperlink sono grigie solo perché non collegate. L'utente legge "non si può fare".
  Collegare queste, nascondere il resto. Cambia la regola in `docs/ui/README.md`.
- **Il gruppo Font non ha un ordine riconoscibile.** Grassetto è in alto, lontano da corsivo e
  sottolineato. Barrato è un trattino; il controllo ortografico sembra una casella spuntata.
- **Shape Fill e Shape Outline non aprono i colori.** Espandono una sezione in Properties. Devono
  aprire la tavolozza sotto il pulsante. Sono attivi anche senza selezione.
- **Player, Preview e Publish si ripetono in quasi tutte le schede.** Su Animations il gruppo si
  comprime pure a 1920 px. Meglio Preview e Publish fissi in alto a destra.
- **Le etichette delle gallerie si toccano**: "FadeFade through blackPush".
- **Insert** ha circa 25 comandi alla pari. In vista: Text, Picture, Shape, Icons, Audio, Video,
  Button, Input, Hotspot, Interaction, Table. Dial, Marker, Spotlight, Scrolling Panel, Mouse,
  Symbol, Reference sotto "Altro".

### B2. La scheda attiva salta

- Si clicca il segnaposto del titolo, e il ribbon passa a **Drawing Tools › Format**. Font e
  dimensione stanno in Home, cioè spariscono mentre si scrive. Il riempimento di un segnaposto
  conta come inserimento (`contextual.rs`, `follow_selection`).
- Deselezionando si torna **sempre a Home**, mai alla scheda di partenza. Inserire tre oggetti di
  fila obbliga a riaprire Insert ogni volta.

**Proposta:** se si scrive, Home. Dopo un inserimento la scheda contestuale appare senza aprirsi.
Alla deselezione si torna alla scheda precedente.

### B3. Colonna destra

Circa 346 px per Properties (quattro schede, tre senza Course: vedi B11) e Triggers (40 % dell'altezza). Ne soffrono entrambi:
Properties mostra poche righe, Triggers taglia le frasi, Variables è una tabella compressa.

**Proposta:**

```
┌────────┬────────────────────────────┬───────────────────────┐
│ Slides │ Canvas                     │ Properties | Triggers │
│        │                            │ (tutta l'altezza)     │
│        ├────────────────────────────┤                       │
│        │ Timeline | States | Notes  ├───────────────────────┤
│        │ (riducibile a una riga)    │ Layers                │
└────────┴────────────────────────────┴───────────────────────┘
```

La scheda Triggers mostra il numero, per esempio "Triggers 5". Variables si apre in una finestra
larga. Questo rivede in parte il layout approvato il 20 dicembre.

### B4. Doppioni

| Cosa | Dove compare oggi | Tenere |
|---|---|---|
| Layer | linguette sopra il canvas, pannello Slide Layers, Insert › Slide Layer | pannello; linguette solo se esistono layer |
| Vista del layer base | "Dim" nel pannello, Show/Dim/Hide sopra il canvas | uno solo |
| Zoom | riquadro sul canvas, barra di stato, scheda View | barra di stato |
| Anteprima | ribbon, "Preview slide" e "Preview course" in basso | pulsante fisso in alto |
| Nuova slide | ribbon Home, ribbon Slides, pannello Slides | ribbon Home e pannello |
| Nuovo stato | riga "+ Hover…" e riquadro "+ Add state" | riquadro con menu |
| Titolo pannello | linguetta "Slide Layers" e sotto "Slide Layers" | linguetta |

### B5. Mappa del corso

![Mappa del corso](5-mappa-corso.jpg)

La mappa resta stretta fra elenco slide, timeline e layer, che lì servono poco. Deve prendere tutta
la larghezza, con a destra solo le proprietà della slide. Le linee fra scene lontane attraversano
le miniature: mostrare solo quelle della slide selezionata.

### B6. Menu

![Menu New Slide](6-nuova-slide.jpg)

- **New Slide** elenca due famiglie di layout quasi uguali, solo testo: "Title" e "Title Slide",
  "Two columns" e "Two Content", "Blank" due volte. Serve una galleria sola con miniature. Quella
  di Slide designs è già fatta bene.
- **Question** elenca 14 tipi senza gruppi, più tre voci "Browse/Insert". Raggruppare in Valutate,
  Sondaggio, Personalizzate.
- **Azioni dei trigger**: elenco piatto e lungo. Raggruppare in Comuni, Media, Corso, Avanzate.
- **Il clic destro su un oggetto non offre "Add trigger"**, l'azione più tipica del programma.
- **Selettore colore**: "U8", R, G, B, A sono del framework. Bastano colori del tema, recenti, esadecimale
  e opacità; il resto sotto "Altri colori".

### B7. Nomi

- L'oggetto è **"button1"** in timeline, stati e trigger, mentre Name è vuoto e sul pulsante c'è
  scritto "Avanti". Usare: nome dato, poi testo visibile, poi tipo ("Pulsante 1").
- Gli stati sono "Normal", poi "hover", "down", "visited" in minuscolo.
- "Partial preview (1 slide)" e "0 errors, 1 warning" sono messaggi da tecnico.

### B8. Primo avvio

![Corso nuovo](1-primo-avvio.jpg)

- La pagina iniziale ha 21 voci a sinistra, 13 spente. Senza corso aperto bastano New, Open, Recent,
  Import, Preferences.
- "Creare un corso vuoto" c'è tre volte: New, New blank course, Blank.
- Sul corso vuoto il riquadro "Add something to this slide" copre i segnaposto che invitano a scrivere.
- Un corso appena creato ha già un avviso. Aggiungere un layer ne crea un secondo. Gli avvisi vanno
  mostrati quando si pubblica, o quando c'è qualcosa da sistemare.
- "Automation on", verde e sempre visibile, non riguarda chi crea corsi. Spostarlo nella scheda AI.

### B9. Inserimento incoerente

Button chiede di disegnare sul canvas, con un suggerimento piccolo in basso a sinistra. Table
compare subito al centro, 3×3, sopra il contenuto. Regola unica: clic per la misura normale,
trascinamento per disegnare, suggerimento vicino al cursore. Per la tabella, griglia righe × colonne.

### B10. Correttore

Segna come errori le parole italiane: controlla solo l'inglese. Spegnerlo quando la lingua del corso
non è supportata.

### B11. Impostazioni del player nel pannello laterale

![Player nel pannello laterale](7-player-nel-pannello.jpg)

Segnalato anche dal proprietario del progetto. **Home › Player** apre Properties › Course: circa
346 px di larghezza e poco più di metà altezza.

- L'anteprima del player è una miniatura illeggibile, proprio dove serve vedere il risultato.
- Funzioni, menu, risorse, glossario, colori, etichette e quiz sono in un'unica colonna da scorrere,
  divisa ancora da "More…".
- Il player riguarda **tutto il corso**. Properties segue la **selezione**: basta cliccare un
  oggetto e le impostazioni del player spariscono.

**Proposta:** una finestra grande "Player", aperta da Home › Player e dal link in Publish. A sinistra
le categorie (Funzioni, Menu, Risorse, Glossario, Colori, Etichette), al centro le opzioni, a destra
un'anteprima grande e aggiornata subito. In basso Salva player, Importa player, OK e Annulla.

**Regola generale:** Properties contiene solo ciò che dipende dalla selezione (Object, Animations,
Slide). La scheda Course sparisce: Player va nella sua finestra, Theme in Design, dati generali in
File › Course Info, quiz e tracciamento in Publish. Questo rivede la decisione del 20 dicembre, che
aveva tolto la finestra Player Properties.

## Cosa funziona già

Galleria forme, galleria Slide designs, ricerca `Ctrl+K` con il percorso del comando, stati con
miniature, riepilogo in chiaro nella finestra dei trigger, cronologia, ribbon del Slide Master.
Sono il livello a cui portare il resto.

## Ordine consigliato

1. **Rifinitura:** A1–A7, nomi (B7), avvisi e "Automation on" (B8), "Add trigger" nel clic destro.
   Poco rischio, effetto subito visibile.
2. **Ribbon:** ordine del gruppo Font, colori dal pulsante, voci spente, schede che non saltano,
   Preview e Publish fissi, menu raggruppati, finestra Player (B1, B2, B6, B9, B11).
3. **Spazio di lavoro:** colonna destra, doppioni, mappa a tutta larghezza (B3–B5).

Ogni fase aggiorna `docs/ui/`. Prima della terza conviene provare un prototipo con 2–3 autori.

**Misura del risultato:** ripetere lo stesso compito (titolo, pulsante, trigger, layer, domanda,
anteprima) e contare clic, cambi di scheda ed errori prima e dopo.
