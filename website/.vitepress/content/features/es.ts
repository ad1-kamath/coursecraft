import type { Features } from './en'

export const es: Features = {
  title: 'Todo lo que incluye',
  text: 'Todo es gratis y funciona en tu ordenador. Las imágenes y los vídeos muestran la aplicación real, en inglés, mientras edita el curso de demostración que viene con su código.',
  contents: 'En esta página',
  play: 'Reproducir el vídeo',
  pause: 'Pausar el vídeo',
  chapters: [
    {
      id: 'timeline', name: 'Línea de tiempo', title: 'La línea de tiempo corre en la diapositiva que editas',
      text: 'Pulsa reproducir y la diapositiva se pone en marcha donde trabajas, con sus animaciones, su sonido y su vídeo. Arrastra el cabezal para ver cualquier momento, mueve una barra y vuelve a reproducir. Sin esperar a ninguna ventana de vista previa.',
      media: [{ name: 'timeline', alt: 'El cabezal recorre la línea de tiempo mientras la diapositiva se anima, y luego se arrastra una barra para que empiece antes', caption: 'Arrastra el cabezal, adelanta el botón y reproduce.' }],
      items: [
        { name: 'Marcas', text: 'Pulsa C mientras la diapositiva se reproduce para marcar un momento y luego alinea objetos con él.' },
        { name: 'Párrafo a párrafo', text: 'Abre un texto en la línea de tiempo y dale a cada párrafo su propio inicio.' },
        { name: 'Al ritmo de la voz', text: 'Vincula textos y viñetas a las palabras de la narración y aparecerán cuando se pronuncien.' },
        { name: 'También en capas y patrones', text: 'Cada capa y cada patrón de diapositivas tiene su propia línea de tiempo.' },
        { name: 'Varias a la vez', text: 'Selecciona varias barras y muévelas juntas. Se ajustan a las marcas y entre sí. O haz que empiecen una tras otra en un solo paso.' },
        { name: 'Duración a medida', text: 'Haz que la diapositiva dure hasta su último objeto o hasta el final de la narración.' },
      ],
    },
    {
      id: 'motion', name: 'Animación', title: 'Mira el efecto antes de elegirlo',
      text: 'Pasa el cursor sobre un efecto y el objeto de tu diapositiva lo reproduce. Hay 26 formas de entrar, que también sirven para salir, 12 formas de llamar la atención y 15 transiciones entre diapositivas.',
      media: [
        { name: 'effects', alt: 'El puntero pasa sobre los efectos de entrada y el botón Next de la diapositiva reproduce cada uno', caption: 'El botón seleccionado reproduce cada efecto al pasar el puntero.' },
        { name: 'path', alt: 'Se dibuja a mano una trayectoria curva en la diapositiva y una estrella la recorre', caption: 'Dibuja una trayectoria a mano y la estrella la sigue.' },
      ],
      items: [
        { name: 'Texto en movimiento', text: 'Todo a la vez, párrafo a párrafo o letra a letra.' },
        { name: 'Trayectorias', text: 'Gira el objeto a lo largo de la trayectoria, inviértela o haz que vuelva al punto de partida.' },
        { name: 'Con un activador', text: 'Inicia una trayectoria o un énfasis cuando el estudiante haga clic, responda o alcance un valor.' },
        { name: 'Copiar animación', text: 'Copia las animaciones de un objeto a otros.' },
        { name: 'Estados suaves', text: 'El tamaño, la rotación, el color y la opacidad cambian con suavidad de un estado a otro.' },
      ],
    },
    {
      id: 'interactivity', name: 'Interactividad', title: 'Una lógica que se lee y se explica',
      text: 'Un activador es una frase: muestra esta capa cuando el estudiante haga clic en esa tarjeta. Si alguno no hace lo que esperabas, el panel Why? enumera qué se ejecutó, qué se omitió y el valor que lo decidió.',
      media: [
        { name: 'why', alt: 'Se hace clic en las tarjetas de la vista previa y el panel Why? enumera los activadores ejecutados y los omitidos', caption: 'Cada clic explicado, incluidos los activadores que no se ejecutaron.' },
        { name: 'states', alt: 'El panel States muestra una tarjeta en reposo, con el cursor encima, visitada y seleccionada', caption: 'Todos los estados de una tarjeta, uno junto a otro.' },
      ],
      items: [
        { name: 'Capas', text: 'Comentarios, pistas y escenas completas que esperan hasta que un activador las llama.' },
        { name: 'Estados', text: 'Con el cursor encima, pulsado, visitado, seleccionado y los que tú crees, cada uno con su texto, sus imágenes y sus colores.' },
        { name: 'Variables', text: 'Las tuyas y 44 ya incluidas para puntuaciones, progreso, tiempo y datos del estudiante.' },
        { name: 'Condiciones', text: 'Ejecuta un activador solo cuando se cumplan. CourseCraft te avisa si la lógica no puede funcionar.' },
        { name: 'Componentes', text: 'Cambia el original y todas las copias del curso lo siguen.' },
      ],
    },
    {
      id: 'insert', name: 'Insertar', title: 'Pon casi de todo en una diapositiva',
      text: 'Parte de doce interacciones que ya funcionan y cámbialo todo en ellas, o construye la tuya pieza a pieza.',
      media: [
        { name: 'interactions', alt: 'La ventana Insert interaction con pestañas, acordeón, tarjetas que giran, línea de tiempo y ocho más', caption: 'Pestañas, tarjetas que giran, pasos de un proceso, decisiones en un escenario y más, listos para editar.' },
        { name: 'charts', alt: 'Un gráfico de columnas seleccionado en una diapositiva, con sus opciones en el panel Properties', caption: 'Siete tipos de gráfico, con datos que puedes pegar desde una hoja de cálculo.' },
      ],
      items: [
        { name: 'Iconos y formas', text: '2171 iconos que se buscan por nombre y formas que puedes recolorear y modificar.' },
        { name: 'Imágenes', text: '18 marcos, recorte, color, zoom, resplandor, reflejo, bordes suaves y 3D. Las imágenes prediseñadas EMF y WMF se ven siempre nítidas.' },
        { name: 'Tablas', text: 'Nueve estilos que siguen el tema, con bordes y sombreado.' },
        { name: 'Controles', text: 'Botones, controles deslizantes, selectores giratorios, zonas activas, marcadores, campos de texto, temporizadores y medidores.' },
        { name: 'De otros sitios', text: 'Animaciones Lottie, YouTube, Vimeo, páginas web y archivos PDF.' },
      ],
    },
    {
      id: 'design', name: 'Diseño', title: 'Un tema para todo el curso',
      text: 'Señala un tema y tu diapositiva se lo pone al instante. Elígelo y lo siguen todas las diapositivas, los gráficos y los botones.',
      media: [{ name: 'themes', alt: 'El puntero pasa sobre los temas y la diapositiva cambia de colores cada vez', caption: 'Al señalar un tema lo ves en la diapositiva, antes de aplicarlo.' }],
      items: [
        { name: 'Patrones de diapositivas', text: 'Distribuciones, marcadores de posición y botones que funcionan en todas las diapositivas que los usan.' },
        { name: 'Veinte diseños de diapositiva', text: 'Títulos, secciones, imágenes, citas y pasos, dibujados con tu tema.' },
        { name: 'Paquetes de temas', text: 'Colores, fuentes y diseños en un solo archivo para compartir. Hay seis incluidos.' },
        { name: 'Tu reproductor', text: 'Elige su distribución, colores, menú, glosario y textos junto a una vista previa en vivo.' },
        { name: 'Cualquier tamaño', text: 'Panorámico, cuadrado, vertical o el que quieras. El contenido se ajusta solo.' },
        { name: 'Efectos superpuestos', text: 'Modos de fusión, fondos desenfocados y varias sombras en un mismo objeto.' },
      ],
    },
    {
      id: 'quiz', name: 'Preguntas', title: 'Catorce tipos de pregunta',
      text: 'Escribe la pregunta en un formulario o directamente en la diapositiva. Cualquier diapositiva que ya hayas diseñado puede convertirse en una pregunta puntuada.',
      media: [{ name: 'questions', alt: 'Una pregunta de opción múltiple en la diapositiva, con sus respuestas, su retroalimentación y su puntuación en el panel Question', caption: 'La pregunta en la diapositiva, con las respuestas y la puntuación al lado.' }],
      items: [
        { name: 'Todos los tipos habituales', text: 'Opción, verdadero o falso, relacionar, secuencia, banco de palabras, numérica, zona activa, arrastrar y soltar, redacción y más.' },
        { name: 'Bancos de preguntas', text: 'Extrae algunas preguntas al azar para que no haya dos intentos iguales.' },
        { name: 'Puntuación', text: 'Puntos por pregunta o por opción, también negativos. También para muchas preguntas a la vez.' },
        { name: 'Retroalimentación', text: 'Por pregunta o por respuesta, con texto, imágenes y sonido.' },
        { name: 'Desde una hoja de cálculo', text: 'Importa una lista de preguntas en lugar de escribirlas.' },
        { name: 'Resultados y certificado', text: 'Diapositivas que muestran la puntuación y un certificado para quien aprueba.' },
      ],
    },
    {
      id: 'sound', name: 'Sonido y vídeo', title: 'Corta el vídeo donde se reproduce',
      text: 'Divide un clip en el cabezal, elige la parte que no quieres y quítala. El archivo de tu disco se queda como estaba, así que puedes recuperar esa parte.',
      media: [{ name: 'cut', alt: 'Un vídeo se divide en dos puntos de la línea de tiempo, se quita la parte central y la diapositiva se reproduce sin ella', caption: 'Dos cortes, un clic en el centro y desaparece.' }],
      items: [
        { name: 'Voces sin la nube', text: 'Convierte texto en narración con la voz Kokoro o con las de tu ordenador. Ambas funcionan sin conexión.' },
        { name: 'Transcripción en tu ordenador', text: 'La voz se convierte en texto sin salir de tu equipo, una vez descargado el modelo.' },
        { name: 'Subtítulos', text: 'Rellénalos con la transcripción y corrígelos escuchando el sonido.' },
        { name: 'Grabación', text: 'Tu micrófono o tu cámara web, directamente en la diapositiva.' },
        { name: 'Preguntas dentro de un vídeo', text: 'Haz una pausa en un punto, pregunta y continúa cuando el estudiante haya respondido.' },
        { name: 'Sonido de fondo', text: 'Música que baja sola mientras habla la narración.' },
      ],
    },
    {
      id: 'languages', name: 'Idiomas', title: 'Un curso, todos los idiomas',
      text: 'Guarda todas las traducciones en el mismo curso. Cada una se ve en su sitio, en las diapositivas, y cada estudiante elige la suya.',
      media: [{ name: 'translations', alt: 'La ventana Translations sobre una diapositiva en italiano, con los textos que faltan por traducir', caption: 'La diapositiva en italiano, con la lista de lo que falta por traducir.' }],
      items: [
        { name: 'XLIFF', text: 'Envía los textos a un traductor y tráelos de vuelta al curso.' },
        { name: 'Con tu propia IA', text: 'Obtén un primer borrador del proveedor o el modelo local que hayas elegido y luego revísalo.' },
        { name: 'También el editor', text: 'Inglés y 26 idiomas más, con el árabe y el urdu dispuestos de derecha a izquierda.' },
        { name: 'Los botones del alumno', text: 'Siguiente, Enviar y todas las demás palabras del reproductor, en 29 idiomas.' },
      ],
    },
    {
      id: 'check', name: 'Revisión', title: 'Encuentra el problema antes que tus estudiantes',
      text: 'Mientras trabajas, CourseCraft busca lógica rota, archivos multimedia que faltan y problemas de accesibilidad, y te lleva a cada uno.',
      media: [{ name: 'check', alt: 'La ventana Check course con la lista de avisos de accesibilidad y cómo corregir cada uno', caption: 'Cada aviso dice a qué pauta se refiere y cómo corregirlo.' }],
      items: [
        { name: 'Accesibilidad', text: 'Contraste, texto alternativo, orden del foco y más, según las WCAG. Muchos avisos se corrigen con un clic.' },
        { name: 'Probar curso', text: 'El curso se recorre solo: un estudiante aprueba, otro suspende y otro sale y vuelve.' },
        { name: 'Panel LMS', text: 'Mira qué le diría el curso a un LMS, sin subirlo.' },
        { name: 'Informe del curso', text: 'Qué corregir, qué mirar y qué está bien, en un archivo para compartir.' },
        { name: 'Todas las pantallas', text: 'Vista previa en tamaño de ordenador, tableta y teléfono, en vertical u horizontal. Una vista de teléfono puede quedar abierta junto a la diapositiva.' },
        { name: 'Para revisores', text: 'Un solo archivo HTML para quien revisa. Ponen comentarios en las diapositivas y tú los incorporas al curso.' },
      ],
    },
    {
      id: 'publish', name: 'Publicación', title: 'Un curso para todos sus destinos',
      text: 'Publica para un LMS en SCORM 1.2, SCORM 2004, cmi5, xAPI o LTI 1.3. El mismo curso se convierte también en un sitio web, un vídeo MP4, un documento de Word o un PDF.',
      media: [
        { name: 'publish', alt: 'La ventana Publish course con web, vídeo, Word, PDF y LMS', caption: 'Elige adónde va y qué cuenta como completado.' },
        { name: 'player', alt: 'La ventana Player con distribuciones y una vista previa en vivo', caption: 'Elige el reproductor que verán tus estudiantes, con una vista previa en vivo al lado.' },
      ],
      items: [
        { name: 'Finalización', text: 'Por diapositivas vistas, resultado del cuestionario, una variable o un activador, solos o combinados.' },
        { name: 'Reanudar', text: 'Los estudiantes pueden seguir donde lo dejaron.' },
        { name: 'Teclado y lectores de pantalla', text: 'El reproductor funciona con ambos.' },
        { name: 'Funciona sin conexión', text: 'Un curso publicado que sigue adelante aunque no haya conexión.' },
        { name: 'Common Cartridge', text: 'Para plataformas de aprendizaje que importan cursos enteros.' },
      ],
    },
    {
      id: 'work', name: 'Tu forma de trabajar', title: 'Rápido a mano, más rápido con un script',
      text: 'Todo lo que hace el editor es un comando con nombre. Escríbelo, aplícalo a cien cursos con un script o déjaselo a un agente de IA.',
      media: [
        { name: 'search', alt: 'La búsqueda de comandos con diapositivas, comandos y paneles en una sola lista', caption: 'Ctrl+K encuentra comandos, paneles y diapositivas.' },
        { name: 'map', alt: 'El Course Map con las escenas del curso y sus diapositivas', caption: 'El Course Map muestra todas las escenas y adónde lleva cada diapositiva.' },
      ],
      items: [
        { name: 'Importación', text: 'PowerPoint, Word y paquetes SCORM, convertidos en diapositivas que puedes editar.' },
        { name: 'Git', text: 'Guarda el curso como una carpeta de texto y multimedia y lee los cambios en palabras sencillas.' },
        { name: 'Línea de comandos y MCP', text: 'Crea, revisa, prueba y publica sin abrir el editor.' },
        { name: 'Tu propia IA, o ninguna', text: 'Desactivada de forma predeterminada. Conecta el proveedor que elijas o un modelo en tu ordenador.' },
        { name: 'Historial de versiones', text: 'Se conservan los guardados anteriores y el autoguardado nunca toca tu archivo.' },
        { name: 'Lecciones guiadas', text: 'Cuatro lecciones cortas dentro del editor: una diapositiva, un cuestionario, una capa y publicar.' },
      ],
    },
  ],
  compare: {
    name: 'Comparativa',
    title: 'Junto a las alternativas',
    text: 'Leímos la documentación pública de las herramientas más conocidas y las agrupamos por tipo. La última parte de la tabla es lo que ellas tienen y CourseCraft, por ahora, no.',
    feature: 'Función',
    columns: ['CourseCraft', 'Programas de pago', 'Herramientas en línea', 'Otras de código abierto'],
    verdicts: { yes: 'Sí', most: 'La mayoría', some: 'Algunas', no: 'No', unknown: 'No consta' },
    groups: {
      own: {
        title: 'Se queda contigo',
        rows: { free: 'Gratis, sin suscripción', systems: 'Una aplicación de escritorio para macOS, Windows y Linux', offline: 'Crear cursos sin conexión', file: 'Proyectos en un formato de texto abierto' },
      },
      build: {
        title: 'Crear diapositivas',
        rows: {
          timeline: 'Una línea de tiempo que corre en la diapositiva', split: 'Dividir y cortar clips en la línea de tiempo de la diapositiva', logic: 'Capas, estados, variables y activadores', why: 'Una explicación de por qué no se ejecutó un activador',
          effects: 'Efectos de entrada, salida y énfasis', paths: 'Trayectorias', charts: 'Gráficos con datos editables', banks: 'Bancos de preguntas', linked: 'Componentes cuyas copias siguen al original',
        },
      },
      speak: {
        title: 'Voz, idiomas y accesibilidad',
        rows: {
          narration: 'Narración a partir de texto', offlineVoice: 'Narración a partir de texto, sin conexión', captions: 'Subtítulos a partir de la voz', transcription: 'Transcripción en tu propio ordenador',
          languages: 'Varios idiomas en un curso', xliff: 'Traducción con archivos XLIFF', accessibility: 'Comprobador de accesibilidad',
        },
      },
      publish: {
        title: 'Publicación',
        rows: {
          scorm: 'SCORM', xapi: 'xAPI', cmi5: 'cmi5', lti: 'LTI', video: 'Vídeo MP4', paper: 'Word o PDF', back: 'De un paquete SCORM a diapositivas editables',
        },
      },
      automate: {
        title: 'Automatización e IA',
        rows: { script: 'Línea de comandos o API', agent: 'Edición de cursos por agentes de IA, mediante MCP', model: 'Tu propio proveedor de IA o un modelo local' },
      },
      missing: {
        title: 'Lo que CourseCraft no tiene, por ahora',
        rows: {
          stock: 'Una biblioteca de imágenes y personajes', recording: 'Grabación de pantalla y simulaciones de software', panorama: 'Imágenes de 360°', review: 'Revisión en línea en un servicio alojado', together: 'Varios autores en un curso al mismo tiempo', support: 'Soporte de pago',
        },
      },
    },
    note: 'Comprobado en diciembre de 2026. «La mayoría» y «Algunas» cuentan las herramientas del grupo, así que una de ellas puede hacer más o menos que el grupo. «No consta» significa que su documentación no lo menciona, no que sea imposible. CourseCraft es un software joven y todavía no está certificado con LMS comerciales.',
    correct: 'Avísanos si hay algún error',
  },
}
