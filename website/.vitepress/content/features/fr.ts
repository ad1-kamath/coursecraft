import type { Features } from './en'

export const fr: Features = {
  title: 'Tout est inclus',
  text: 'Tout est gratuit et fonctionne sur votre ordinateur. Les images et les films montrent la vraie application, en anglais, en train de modifier le cours de démonstration fourni avec son code source.',
  contents: 'Sur cette page',
  play: 'Lire le film',
  pause: 'Mettre le film en pause',
  chapters: [
    {
      id: 'timeline', name: 'Timeline', title: 'La timeline défile sur la diapositive que vous modifiez',
      text: 'Appuyez sur lecture et la diapositive s’exécute là où vous travaillez, avec ses animations, son audio et sa vidéo. Faites glisser la tête de lecture pour voir n’importe quel instant, déplacez une barre, relancez. Aucune fenêtre d’aperçu à attendre.',
      media: [{ name: 'timeline', alt: 'La tête de lecture avance sur la timeline pendant que la diapositive s’anime, puis une barre est déplacée pour commencer plus tôt', caption: 'Déplacez la tête de lecture, avancez le bouton, lancez la lecture.' }],
      items: [
        { name: 'Points de synchro', text: 'Appuyez sur C pendant la lecture pour marquer un instant, puis alignez des objets dessus.' },
        { name: 'Paragraphe par paragraphe', text: 'Ouvrez un texte sur la timeline et donnez à chaque paragraphe son propre début.' },
        { name: 'Calé sur la voix', text: 'Associez textes et puces aux mots de la voix off : ils apparaissent quand ils sont prononcés.' },
        { name: 'Calques et masques aussi', text: 'Chaque calque et chaque masque de diapositive a sa propre timeline.' },
        { name: 'Plusieurs à la fois', text: 'Sélectionnez plusieurs barres et déplacez-les ensemble. Elles s’alignent sur les points de synchro et entre elles. Ou faites-les démarrer l’une après l’autre en une seule étape.' },
        { name: 'Durée sur mesure', text: 'Réglez la durée de la diapositive sur son dernier objet ou sur la fin de la voix off.' },
      ],
    },
    {
      id: 'motion', name: 'Animation', title: 'Voyez l’effet avant de le choisir',
      text: 'Survolez un effet et l’objet de votre diapositive le joue. Il y a 26 façons d’entrer, qui servent aussi à sortir, 12 façons d’attirer l’attention et 15 transitions entre diapositives.',
      media: [
        { name: 'effects', alt: 'Le pointeur passe sur les effets d’entrée et le bouton Next de la diapositive les joue un par un', caption: 'Le bouton sélectionné joue chaque effet au passage du pointeur.' },
        { name: 'path', alt: 'Une trajectoire courbe est dessinée à la main sur la diapositive et une étoile la parcourt', caption: 'Dessinez une trajectoire à la main, l’étoile la suit.' },
      ],
      items: [
        { name: 'Texte animé', text: 'D’un bloc, paragraphe par paragraphe ou lettre par lettre.' },
        { name: 'Trajectoires', text: 'Orientez l’objet le long de la trajectoire, inversez-la ou ramenez-le à son point de départ.' },
        { name: 'Sur un déclencheur', text: 'Lancez une trajectoire ou une accentuation quand l’apprenant clique, répond ou atteint une valeur.' },
        { name: 'Pinceau d’animation', text: 'Copiez les animations d’un objet sur d’autres.' },
        { name: 'États en douceur', text: 'Taille, rotation, couleur et opacité passent progressivement d’un état à l’autre.' },
      ],
    },
    {
      id: 'interactivity', name: 'Interactivité', title: 'Une logique qui se lit et s’explique',
      text: 'Un déclencheur est une phrase : afficher ce calque quand l’apprenant clique sur cette carte. Si l’un d’eux ne fait pas ce que vous attendiez, le panneau Why? indique ce qui s’est exécuté, ce qui a été ignoré et la valeur qui en a décidé.',
      media: [
        { name: 'why', alt: 'On clique sur des cartes dans l’aperçu et le panneau Why? énumère les déclencheurs exécutés et ceux qui ont été ignorés', caption: 'Chaque clic expliqué, y compris les déclencheurs qui ne se sont pas exécutés.' },
        { name: 'states', alt: 'Le panneau States montre une carte au repos, au survol, visitée et sélectionnée', caption: 'Tous les états d’une carte, côte à côte.' },
      ],
      items: [
        { name: 'Calques', text: 'Feedbacks, indices et scènes entières qui attendent qu’un déclencheur les appelle.' },
        { name: 'États', text: 'Survolé, enfoncé, visité, sélectionné et les vôtres, chacun avec ses textes, ses images et ses couleurs.' },
        { name: 'Variables', text: 'Les vôtres, plus 44 intégrées pour les scores, la progression, le temps et l’apprenant.' },
        { name: 'Conditions', text: 'Un déclencheur ne s’exécute que si elles sont vraies. CourseCraft vous avertit quand la logique ne peut pas fonctionner.' },
        { name: 'Composants', text: 'Modifiez l’original et toutes les copies du cours suivent.' },
      ],
    },
    {
      id: 'insert', name: 'Insertion', title: 'Mettez presque tout sur une diapositive',
      text: 'Partez de douze interactions qui fonctionnent déjà et changez-y tout ce que vous voulez, ou construisez la vôtre pièce par pièce.',
      media: [
        { name: 'interactions', alt: 'La fenêtre Insert interaction avec onglets, accordéon, cartes à retourner, frise chronologique et huit autres', caption: 'Onglets, cartes à retourner, étapes d’un processus, choix dans un scénario et plus encore, prêts à modifier.' },
        { name: 'charts', alt: 'Un histogramme sélectionné sur une diapositive, avec ses options dans le panneau Properties', caption: 'Sept types de graphiques, avec des données à coller depuis un tableur.' },
      ],
      items: [
        { name: 'Icônes et formes', text: '2 171 icônes à chercher par nom, et des formes à recolorer et à remodeler.' },
        { name: 'Images', text: '18 cadres, recadrage, couleurs, zoom, lueur, reflet, contours adoucis et 3D. Les cliparts EMF et WMF restent nets.' },
        { name: 'Tableaux', text: 'Neuf styles qui suivent le thème, avec bordures et trame de fond.' },
        { name: 'Contrôles', text: 'Boutons, curseurs, molettes, zones cliquables, marqueurs, champs de texte, minuteurs et jauges.' },
        { name: 'Venus d’ailleurs', text: 'Animations Lottie, YouTube, Vimeo, pages web et fichiers PDF.' },
      ],
    },
    {
      id: 'design', name: 'Design', title: 'Un thème pour tout le cours',
      text: 'Pointez un thème et votre diapositive l’adopte aussitôt. Choisissez-le et toutes les diapositives, tous les graphiques et tous les boutons suivent.',
      media: [{ name: 'themes', alt: 'Le pointeur passe sur les thèmes et la diapositive change de couleurs à chaque fois', caption: 'Pointez un thème pour le voir sur la diapositive avant de l’appliquer.' }],
      items: [
        { name: 'Masques de diapositive', text: 'Dispositions, espaces réservés et boutons actifs, repris sur toutes les diapositives qui les utilisent.' },
        { name: 'Vingt modèles de diapositive', text: 'Titres, sections, images, citations et étapes, dessinés d’après votre thème.' },
        { name: 'Packs de thème', text: 'Couleurs, polices et modèles dans un seul fichier à partager. Six sont inclus.' },
        { name: 'Votre lecteur', text: 'Choisissez sa disposition, ses couleurs, son menu, son glossaire et ses libellés à côté d’un aperçu en direct.' },
        { name: 'Tous les formats', text: 'Panoramique, carré, portrait ou le vôtre. Le contenu s’ajuste pour vous.' },
        { name: 'Effets superposés', text: 'Modes de fusion, arrière-plans floutés et plusieurs ombres sur un même objet.' },
      ],
    },
    {
      id: 'quiz', name: 'Questions', title: 'Quatorze types de questions',
      text: 'Rédigez une question dans un formulaire ou directement sur la diapositive. Toute diapositive déjà conçue peut devenir une question notée.',
      media: [{ name: 'questions', alt: 'Une question à choix multiple sur la diapositive, avec ses réponses, son feedback et sa notation dans le panneau Question', caption: 'La question sur la diapositive, ses réponses et sa notation à côté.' }],
      items: [
        { name: 'Tous les types courants', text: 'Choix, vrai ou faux, association, séquence, banque de mots, numérique, zone cliquable, glisser-déposer, rédaction et plus encore.' },
        { name: 'Banques de questions', text: 'Tirez quelques questions au hasard pour que chaque tentative soit différente.' },
        { name: 'Notation', text: 'Des points par question ou par choix, y compris négatifs. Réglez-les sur plusieurs questions à la fois.' },
        { name: 'Feedback', text: 'Par question ou par réponse, avec du texte, des images et du son.' },
        { name: 'Depuis un tableur', text: 'Importez une liste de questions au lieu de les saisir.' },
        { name: 'Résultats et certificat', text: 'Des diapositives qui affichent le score, et un certificat pour ceux qui réussissent.' },
      ],
    },
    {
      id: 'sound', name: 'Son et vidéo', title: 'Coupez la vidéo là où elle est lue',
      text: 'Divisez un clip à la tête de lecture, choisissez la partie dont vous ne voulez pas et retirez-la. Le fichier sur votre disque reste intact : vous pouvez donc la récupérer.',
      media: [{ name: 'cut', alt: 'Une vidéo est divisée à deux endroits de la timeline, la partie du milieu est retirée et la diapositive est lue sans elle', caption: 'Deux coupes, un clic au milieu, et le passage disparaît.' }],
      items: [
        { name: 'Des voix sans le cloud', text: 'Transformez le texte en voix off avec la voix Kokoro ou celles de votre ordinateur. Les deux fonctionnent hors ligne.' },
        { name: 'Transcription sur votre ordinateur', text: 'La parole devient du texte sans quitter votre machine, une fois le modèle téléchargé.' },
        { name: 'Sous-titres', text: 'Remplissez-les à partir de la transcription, puis corrigez-les en écoutant le son.' },
        { name: 'Enregistrement', text: 'Votre micro ou votre webcam, directement sur la diapositive.' },
        { name: 'Questions dans une vidéo', text: 'Mettez en pause à un moment précis, posez la question et reprenez quand l’apprenant a répondu.' },
        { name: 'Fond sonore', text: 'Une musique qui baisse d’elle-même pendant que la voix off parle.' },
      ],
    },
    {
      id: 'languages', name: 'Langues', title: 'Un seul cours, toutes les langues',
      text: 'Gardez toutes les traductions dans le même cours. Chacune s’affiche en place sur les diapositives, et les apprenants choisissent la leur.',
      media: [{ name: 'translations', alt: 'La fenêtre Translations sur une diapositive en italien, avec les textes qui restent à traduire', caption: 'La diapositive en italien, avec la liste de ce qui reste à traduire.' }],
      items: [
        { name: 'XLIFF', text: 'Envoyez les textes à un traducteur, puis réintégrez-les dans le cours.' },
        { name: 'Avec votre propre IA', text: 'Obtenez un premier jet du fournisseur ou du modèle local que vous avez choisi, puis relisez-le.' },
        { name: 'L’éditeur aussi', text: 'L’anglais et 26 autres langues, avec l’arabe et l’ourdou présentés de droite à gauche.' },
        { name: 'Les boutons de l’apprenant', text: 'Suivant, Valider et tous les autres mots du lecteur, en 29 langues.' },
      ],
    },
    {
      id: 'check', name: 'Vérifications', title: 'Trouvez le problème avant vos apprenants',
      text: 'Pendant que vous travaillez, CourseCraft cherche la logique défaillante, les médias manquants et les problèmes d’accessibilité, et vous mène à chacun d’eux.',
      media: [{ name: 'check', alt: 'La fenêtre Check course avec sa liste de remarques d’accessibilité et la façon de corriger chacune', caption: 'Chaque remarque indique la règle concernée et comment corriger.' }],
      items: [
        { name: 'Accessibilité', text: 'Contraste, texte alternatif, ordre du focus et plus encore, vérifiés selon les WCAG. Beaucoup de points se corrigent en un clic.' },
        { name: 'Test du cours', text: 'Le cours se joue tout seul : un apprenant réussit, un autre échoue, un troisième part et revient.' },
        { name: 'Panneau LMS', text: 'Voyez ce que le cours dirait à un LMS, sans l’y déposer.' },
        { name: 'Rapport du cours', text: 'Ce qu’il faut corriger, ce qu’il faut regarder et ce qui va bien, dans un fichier à partager.' },
        { name: 'Tous les écrans', text: 'Un aperçu au format ordinateur, tablette et téléphone, en portrait ou en paysage. Une vue téléphone peut rester ouverte à côté de la diapositive.' },
        { name: 'Pour la relecture', text: 'Un seul fichier HTML pour les relecteurs. Ils épinglent leurs commentaires sur les diapositives et vous les réintégrez.' },
      ],
    },
    {
      id: 'publish', name: 'Publication', title: 'Un cours, toutes ses destinations',
      text: 'Publiez pour un LMS en SCORM 1.2, SCORM 2004, cmi5, xAPI ou LTI 1.3. Le même cours devient aussi un site web, une vidéo MP4, un document Word ou un PDF.',
      media: [
        { name: 'publish', alt: 'La fenêtre Publish course avec web, vidéo, Word, PDF et LMS', caption: 'Choisissez où il va et ce qui compte comme terminé.' },
        { name: 'player', alt: 'La fenêtre Player avec ses dispositions et un aperçu en direct', caption: 'Choisissez le lecteur que verront vos apprenants, à côté d’un aperçu en direct.' },
      ],
      items: [
        { name: 'Achèvement', text: 'Selon les diapositives vues, le résultat du quiz, une variable ou un déclencheur, seuls ou combinés.' },
        { name: 'Reprise', text: 'Les apprenants peuvent reprendre là où ils se sont arrêtés.' },
        { name: 'Clavier et lecteurs d’écran', text: 'Le lecteur de cours fonctionne avec les deux.' },
        { name: 'Fonctionne hors ligne', text: 'Un cours publié qui continue sans connexion.' },
        { name: 'Common Cartridge', text: 'Pour les plateformes de formation qui importent des cours entiers.' },
      ],
    },
    {
      id: 'work', name: 'Votre façon de travailler', title: 'Rapide à la main, plus encore par script',
      text: 'Tout ce que fait l’éditeur est une commande qui porte un nom. Tapez-la, appliquez-la à cent cours par script ou confiez-la à un agent IA.',
      media: [
        { name: 'search', alt: 'La recherche de commandes avec diapositives, commandes et panneaux dans une seule liste', caption: 'Ctrl+K trouve les commandes, les panneaux et les diapositives.' },
        { name: 'map', alt: 'La Course Map avec les scènes du cours et leurs diapositives', caption: 'La Course Map montre chaque scène et où mène chaque diapositive.' },
      ],
      items: [
        { name: 'Import', text: 'PowerPoint, Word et packages SCORM, transformés en diapositives modifiables.' },
        { name: 'Git', text: 'Conservez un cours comme un dossier de textes et de médias, et lisez les changements en langage clair.' },
        { name: 'Ligne de commande et MCP', text: 'Créez, vérifiez, testez et publiez sans ouvrir l’éditeur.' },
        { name: 'Votre propre IA, ou aucune', text: 'Désactivée par défaut. Connectez le fournisseur de votre choix ou un modèle sur votre ordinateur.' },
        { name: 'Historique des versions', text: 'Les enregistrements précédents sont conservés, et la sauvegarde automatique ne touche jamais à votre fichier.' },
        { name: 'Leçons guidées', text: 'Quatre courtes leçons dans l’éditeur : une diapositive, un quiz, un calque, la publication.' },
      ],
    },
  ],
  compare: {
    name: 'Comparatif',
    title: 'Face aux autres solutions',
    text: 'Nous avons lu la documentation publique des outils les plus connus et les avons regroupés par type. La dernière partie du tableau présente ce qu’ils ont et que CourseCraft n’a pas, pour l’instant.',
    feature: 'Fonctionnalité',
    columns: ['CourseCraft', 'Logiciels payants', 'Outils en ligne', 'Autres outils open source'],
    verdicts: { yes: 'Oui', most: 'La plupart', some: 'Certains', no: 'Non', unknown: 'Rien trouvé' },
    groups: {
      own: {
        title: 'Tout reste à vous',
        rows: { free: 'Gratuit, sans abonnement', systems: 'Une application de bureau pour macOS, Windows et Linux', offline: 'Créer des cours hors ligne', file: 'Des projets dans un format texte ouvert' },
      },
      build: {
        title: 'Création des diapositives',
        rows: {
          timeline: 'Une timeline lue sur la diapositive', split: 'Diviser et couper les clips sur la timeline de la diapositive', logic: 'Calques, états, variables et déclencheurs', why: 'Une explication quand un déclencheur ne s’exécute pas',
          effects: 'Effets d’entrée, de sortie et d’accentuation', paths: 'Trajectoires', charts: 'Graphiques à données modifiables', banks: 'Banques de questions', linked: 'Composants dont les copies suivent l’original',
        },
      },
      speak: {
        title: 'Voix, langues et accessibilité',
        rows: {
          narration: 'Voix off à partir du texte', offlineVoice: 'Voix off à partir du texte, hors ligne', captions: 'Sous-titres à partir de la parole', transcription: 'Transcription sur votre propre ordinateur',
          languages: 'Plusieurs langues dans un cours', xliff: 'Traduction avec des fichiers XLIFF', accessibility: 'Vérificateur d’accessibilité',
        },
      },
      publish: {
        title: 'Publication',
        rows: {
          scorm: 'SCORM', xapi: 'xAPI', cmi5: 'cmi5', lti: 'LTI', video: 'Vidéo MP4', paper: 'Word ou PDF', back: 'D’un package SCORM à des diapositives modifiables',
        },
      },
      automate: {
        title: 'Automatisation et IA',
        rows: { script: 'Ligne de commande ou API', agent: 'Modification des cours par des agents IA, via MCP', model: 'Votre propre fournisseur d’IA ou un modèle local' },
      },
      missing: {
        title: 'Ce que CourseCraft n’a pas, pour l’instant',
        rows: {
          stock: 'Une bibliothèque d’images et de personnages', recording: 'Capture vidéo d’écran et simulations de logiciels', panorama: 'Images à 360°', review: 'Relecture en ligne sur un service hébergé', together: 'Plusieurs auteurs dans un cours en même temps', support: 'Assistance payante',
        },
      },
    },
    note: 'Vérifié en décembre 2026. « La plupart » et « Certains » comptent les outils du groupe : l’un d’eux peut donc faire plus ou moins que le groupe. « Rien trouvé » signifie que leur documentation n’en parle pas, pas que c’est impossible. CourseCraft est un logiciel jeune et n’est pas encore certifié avec les LMS commerciaux.',
    correct: 'Signaler une erreur',
  },
}
