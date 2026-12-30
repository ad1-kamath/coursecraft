import type { Features } from './en'

export const pt: Features = {
  title: 'Tudo já vem incluído',
  text: 'É tudo grátis e funciona no seu próprio computador. As imagens e os filmes mostram o aplicativo real, em inglês, editando o curso de demonstração que vem com o código.',
  contents: 'Nesta página',
  play: 'Reproduzir o filme',
  pause: 'Pausar o filme',
  chapters: [
    {
      id: 'timeline', name: 'Linha do tempo', title: 'A linha do tempo roda no slide que você está editando',
      text: 'Aperte play e o slide roda ali onde você trabalha, com animações, som e vídeo. Arraste o cursor de reprodução para ver qualquer momento, mova uma barra, reproduza de novo. Sem esperar por uma janela de pré-visualização.',
      media: [{ name: 'timeline', alt: 'O cursor de reprodução percorre a linha do tempo enquanto o slide é animado, e depois uma barra é arrastada para começar mais cedo', caption: 'Arraste o cursor, adiante o botão, reproduza.' }],
      items: [
        { name: 'Marcas de tempo', text: 'Pressione C enquanto o slide roda para marcar um momento e depois alinhe objetos a ele.' },
        { name: 'Parágrafo por parágrafo', text: 'Abra um texto na linha do tempo e dê a cada parágrafo o seu próprio início.' },
        { name: 'No ritmo da voz', text: 'Associe textos e tópicos às palavras da narração, e eles aparecem quando são falados.' },
        { name: 'Camadas e slides mestres também', text: 'Cada camada e cada slide mestre tem sua própria linha do tempo.' },
        { name: 'Várias de uma vez', text: 'Selecione várias barras e mova todas juntas. Elas se encaixam nas marcas e umas nas outras. Ou faça com que comecem uma após a outra em um só passo.' },
        { name: 'Duração sob medida', text: 'Ajuste a duração do slide ao último objeto ou ao fim da narração.' },
      ],
    },
    {
      id: 'motion', name: 'Animação', title: 'Veja o efeito antes de escolher',
      text: 'Passe o mouse sobre um efeito e o objeto no seu slide o reproduz. São 26 formas de entrar, que também servem para sair, 12 formas de chamar a atenção e 15 transições de slide.',
      media: [
        { name: 'effects', alt: 'O ponteiro passa pelos efeitos de entrada e o botão Next no slide reproduz cada um', caption: 'O botão selecionado reproduz cada efeito quando o ponteiro passa.' },
        { name: 'path', alt: 'Uma trajetória curva é desenhada à mão no slide e uma estrela a percorre', caption: 'Desenhe uma trajetória à mão e a estrela a segue.' },
      ],
      items: [
        { name: 'Texto em movimento', text: 'De uma vez, parágrafo por parágrafo ou letra por letra.' },
        { name: 'Trajetórias de movimento', text: 'Gire o objeto ao longo da trajetória, inverta-a ou traga-o de volta ao ponto de partida.' },
        { name: 'Com um gatilho', text: 'Inicie uma trajetória ou uma ênfase quando o aluno clicar, responder ou atingir um valor.' },
        { name: 'Pincel de animação', text: 'Copie as animações de um objeto para outros.' },
        { name: 'Estados suaves', text: 'Tamanho, rotação, cor e opacidade passam suavemente de um estado para o outro.' },
      ],
    },
    {
      id: 'interactivity', name: 'Interatividade', title: 'Uma lógica que se lê e se explica',
      text: 'Um gatilho é uma frase: mostrar esta camada quando o aluno clicar naquele cartão. Se algum não fizer o que você esperava, o painel Why? lista o que foi executado, o que foi ignorado e o valor que decidiu.',
      media: [
        { name: 'why', alt: 'Cartões são clicados na pré-visualização e o painel Why? lista os gatilhos executados e os que foram ignorados', caption: 'Cada clique explicado, incluindo os gatilhos que não foram executados.' },
        { name: 'states', alt: 'O painel States mostra um cartão em repouso, com o mouse sobre ele, visitado e selecionado', caption: 'Todos os estados de um cartão, lado a lado.' },
      ],
      items: [
        { name: 'Camadas', text: 'Feedback, dicas e cenas inteiras que esperam até um gatilho chamar.' },
        { name: 'Estados', text: 'Mouse sobre, pressionado, visitado, selecionado e os que você criar, cada um com seu texto, suas imagens e suas cores.' },
        { name: 'Variáveis', text: 'As suas e mais 44 incluídas para pontuação, progresso, tempo e dados do aluno.' },
        { name: 'Condições', text: 'Execute um gatilho só quando elas forem verdadeiras. O CourseCraft avisa quando a lógica não tem como funcionar.' },
        { name: 'Componentes', text: 'Mude o original e todas as cópias do curso acompanham.' },
      ],
    },
    {
      id: 'insert', name: 'Inserir', title: 'Coloque quase tudo em um slide',
      text: 'Comece com doze interações que já funcionam e mude tudo nelas, ou monte a sua a partir das peças.',
      media: [
        { name: 'interactions', alt: 'A janela Insert interaction com guias, sanfona, cartões que viram, linha do tempo e mais oito', caption: 'Guias, cartões que viram, passos de um processo, escolhas em um cenário e mais, prontos para editar.' },
        { name: 'charts', alt: 'Um gráfico de colunas selecionado em um slide, com suas opções no painel Properties', caption: 'Sete tipos de gráfico, com dados que você pode colar de uma planilha.' },
      ],
      items: [
        { name: 'Ícones e formas', text: '2.171 ícones para buscar pelo nome e formas que você pode recolorir e remodelar.' },
        { name: 'Imagens', text: '18 molduras, corte, cores, zoom, brilho, reflexo, bordas suaves e 3D. Cliparts EMF e WMF continuam nítidos.' },
        { name: 'Tabelas', text: 'Nove estilos que seguem o tema, com bordas e sombreamento.' },
        { name: 'Controles', text: 'Botões, controles deslizantes, seletores giratórios, áreas clicáveis, marcadores, campos de texto, cronômetros e medidores.' },
        { name: 'De outros lugares', text: 'Animações Lottie, YouTube, Vimeo, páginas da web e arquivos PDF.' },
      ],
    },
    {
      id: 'design', name: 'Design', title: 'Um tema para o curso inteiro',
      text: 'Aponte para um tema e o seu slide o veste na hora. Escolha-o e todos os slides, gráficos e botões acompanham.',
      media: [{ name: 'themes', alt: 'O ponteiro passa pelos temas e o slide muda de cores a cada vez', caption: 'Aponte para um tema e veja-o no slide antes de aplicar.' }],
      items: [
        { name: 'Slides mestres', text: 'Layouts, espaços reservados e botões que funcionam em todos os slides que os usam.' },
        { name: 'Vinte modelos de slide', text: 'Títulos, seções, imagens, citações e passos, desenhados com o seu tema.' },
        { name: 'Pacotes de temas', text: 'Cores, fontes e modelos em um arquivo que você pode compartilhar. Seis já vêm incluídos.' },
        { name: 'O seu player', text: 'Escolha layout, cores, menu, glossário e rótulos ao lado de uma prévia ao vivo.' },
        { name: 'Qualquer tamanho', text: 'Widescreen, quadrado, retrato ou o seu próprio. O conteúdo é ajustado para você.' },
        { name: 'Efeitos em camadas', text: 'Modos de mesclagem, fundos desfocados e várias sombras em um mesmo objeto.' },
      ],
    },
    {
      id: 'quiz', name: 'Perguntas', title: 'Catorze tipos de pergunta',
      text: 'Escreva a pergunta em um formulário ou direto no slide. Qualquer slide que você já criou pode virar uma pergunta avaliada.',
      media: [{ name: 'questions', alt: 'Uma pergunta de múltipla escolha no slide, com respostas, feedback e pontuação no painel Question', caption: 'A pergunta no slide, com as respostas e a pontuação ao lado.' }],
      items: [
        { name: 'Todos os tipos comuns', text: 'Escolha, verdadeiro ou falso, associação, sequência, banco de palavras, numérica, área clicável, arrastar e soltar, dissertativa e mais.' },
        { name: 'Bancos de perguntas', text: 'Sorteie algumas perguntas para que nenhuma tentativa seja igual à outra.' },
        { name: 'Pontuação', text: 'Pontos por pergunta ou por opção, inclusive negativos. Vale também para muitas perguntas de uma vez.' },
        { name: 'Feedback', text: 'Por pergunta ou por resposta, com texto, imagens e som.' },
        { name: 'De uma planilha', text: 'Importe uma lista de perguntas em vez de digitar uma a uma.' },
        { name: 'Resultados e certificado', text: 'Slides que mostram a pontuação e um certificado para quem é aprovado.' },
      ],
    },
    {
      id: 'sound', name: 'Som e vídeo', title: 'Corte o vídeo onde ele roda',
      text: 'Divida um clipe no cursor de reprodução, escolha a parte que você não quer e remova. O arquivo no seu disco continua como estava, então dá para trazer a parte de volta.',
      media: [{ name: 'cut', alt: 'Um vídeo é dividido em dois pontos da linha do tempo, a parte do meio é removida e o slide roda sem ela', caption: 'Dois cortes, um clique no meio, e ele some.' }],
      items: [
        { name: 'Vozes sem a nuvem', text: 'Transforme texto em narração com a voz Kokoro ou com as do seu computador. Ambas funcionam offline.' },
        { name: 'Transcrição no seu computador', text: 'A fala vira texto sem sair da sua máquina, depois que o modelo é baixado.' },
        { name: 'Legendas', text: 'Preencha com a transcrição e depois corrija ouvindo o som.' },
        { name: 'Gravação', text: 'Seu microfone ou sua webcam, direto no slide.' },
        { name: 'Perguntas dentro de um vídeo', text: 'Pause em um ponto, pergunte e continue quando o aluno responder.' },
        { name: 'Som de fundo', text: 'Música que abaixa sozinha enquanto a narração fala.' },
      ],
    },
    {
      id: 'languages', name: 'Idiomas', title: 'Um curso, todos os idiomas',
      text: 'Mantenha todas as traduções no mesmo curso. Os slides mostram cada uma no lugar, e os alunos escolhem a sua.',
      media: [{ name: 'translations', alt: 'A janela Translations sobre um slide em italiano, com os textos que faltam traduzir', caption: 'O slide em italiano, com a lista do que falta traduzir.' }],
      items: [
        { name: 'XLIFF', text: 'Envie os textos a um tradutor e traga-os de volta para o curso.' },
        { name: 'Com a sua própria IA', text: 'Receba um primeiro rascunho do provedor ou do modelo local que você escolheu e depois revise.' },
        { name: 'O editor também', text: 'Inglês e mais 26 idiomas, com árabe e urdu dispostos da direita para a esquerda.' },
        { name: 'Os botões do aluno', text: 'Avançar, Enviar e todas as outras palavras do player, em 29 idiomas.' },
      ],
    },
    {
      id: 'check', name: 'Verificação', title: 'Ache o problema antes dos alunos',
      text: 'Enquanto você trabalha, o CourseCraft procura lógica com defeito, mídias ausentes e problemas de acessibilidade, e leva você até cada um.',
      media: [{ name: 'check', alt: 'A janela Check course com a lista de observações de acessibilidade e como corrigir cada uma', caption: 'Cada observação diz de qual diretriz trata e como corrigir.' }],
      items: [
        { name: 'Acessibilidade', text: 'Contraste, texto alternativo, ordem de foco e mais, conferidos segundo as WCAG. Muitos avisos são corrigidos com um clique.' },
        { name: 'Testar curso', text: 'O curso roda sozinho: um aluno passa, outro não, e outro sai e volta.' },
        { name: 'Painel LMS', text: 'Veja o que o curso diria a um LMS, sem enviá-lo.' },
        { name: 'Relatório do curso', text: 'O que corrigir, o que conferir e o que está bom, em um arquivo que você pode compartilhar.' },
        { name: 'Todas as telas', text: 'Prévia em tamanho de computador, tablet e celular, na vertical ou na horizontal. Uma visão de celular pode ficar aberta ao lado do slide.' },
        { name: 'Para revisão', text: 'Um único arquivo HTML para os revisores. Eles fixam comentários nos slides e você os traz de volta para o curso.' },
      ],
    },
    {
      id: 'publish', name: 'Publicação', title: 'Um curso para todos os destinos',
      text: 'Publique para um LMS em SCORM 1.2, SCORM 2004, cmi5, xAPI ou LTI 1.3. O mesmo curso também vira um site, um vídeo MP4, um documento do Word ou um PDF.',
      media: [
        { name: 'publish', alt: 'A janela Publish course com web, vídeo, Word, PDF e LMS', caption: 'Escolha para onde ele vai e o que conta como concluído.' },
        { name: 'player', alt: 'A janela Player com layouts e uma prévia ao vivo', caption: 'Escolha o player que os alunos veem, ao lado de uma prévia ao vivo.' },
      ],
      items: [
        { name: 'Conclusão', text: 'Por slides vistos, resultado do quiz, uma variável ou um gatilho, sozinhos ou juntos.' },
        { name: 'Retomada', text: 'Os alunos podem continuar de onde pararam.' },
        { name: 'Teclado e leitores de tela', text: 'O player funciona com ambos.' },
        { name: 'Funciona offline', text: 'Um curso publicado que continua sem conexão.' },
        { name: 'Common Cartridge', text: 'Para plataformas de aprendizagem que importam cursos inteiros.' },
      ],
    },
    {
      id: 'work', name: 'Seu jeito de trabalhar', title: 'Rápido à mão, mais rápido com script',
      text: 'Tudo o que o editor faz é um comando com nome. Digite, aplique em cem cursos com um script ou entregue a um agente de IA.',
      media: [
        { name: 'search', alt: 'A pesquisa de comandos com slides, comandos e painéis em uma só lista', caption: 'Ctrl+K encontra comandos, painéis e slides.' },
        { name: 'map', alt: 'O Course Map com as cenas do curso e seus slides', caption: 'O Course Map mostra todas as cenas e para onde cada slide leva.' },
      ],
      items: [
        { name: 'Importação', text: 'PowerPoint, Word e pacotes SCORM, transformados em slides que você pode editar.' },
        { name: 'Git', text: 'Mantenha o curso como uma pasta de texto e mídia e leia as mudanças em palavras simples.' },
        { name: 'Linha de comando e MCP', text: 'Crie, verifique, teste e publique sem abrir o editor.' },
        { name: 'Sua própria IA, ou nenhuma', text: 'Desativada por padrão. Conecte um provedor à sua escolha ou um modelo no seu computador.' },
        { name: 'Histórico de versões', text: 'Os salvamentos anteriores são mantidos, e o salvamento automático nunca toca no seu arquivo.' },
        { name: 'Lições guiadas', text: 'Quatro lições curtas dentro do editor: um slide, um quiz, uma camada e a publicação.' },
      ],
    },
  ],
  compare: {
    name: 'Comparativo',
    title: 'Ao lado das alternativas',
    text: 'Lemos a documentação pública das ferramentas mais conhecidas e as agrupamos por tipo. A última parte da tabela é o que elas têm e o CourseCraft, por enquanto, não.',
    feature: 'Recurso',
    columns: ['CourseCraft', 'Programas pagos', 'Ferramentas online', 'Outras de código aberto'],
    verdicts: { yes: 'Sim', most: 'A maioria', some: 'Algumas', no: 'Não', unknown: 'Nada encontrado' },
    groups: {
      own: {
        title: 'Fica com você',
        rows: { free: 'Grátis, sem assinatura', systems: 'Um aplicativo de desktop para macOS, Windows e Linux', offline: 'Criar cursos offline', file: 'Projetos em um formato de texto aberto' },
      },
      build: {
        title: 'Criação de slides',
        rows: {
          timeline: 'Uma linha do tempo que roda no slide', split: 'Dividir e cortar clipes na linha do tempo do slide', logic: 'Camadas, estados, variáveis e gatilhos', why: 'Uma explicação de por que um gatilho não foi executado',
          effects: 'Efeitos de entrada, saída e ênfase', paths: 'Trajetórias de movimento', charts: 'Gráficos com dados editáveis', banks: 'Bancos de perguntas', linked: 'Componentes cujas cópias seguem o original',
        },
      },
      speak: {
        title: 'Voz, idiomas e acessibilidade',
        rows: {
          narration: 'Narração a partir de texto', offlineVoice: 'Narração a partir de texto, offline', captions: 'Legendas a partir da fala', transcription: 'Transcrição no próprio computador',
          languages: 'Vários idiomas em um curso', xliff: 'Tradução com arquivos XLIFF', accessibility: 'Verificador de acessibilidade',
        },
      },
      publish: {
        title: 'Publicação',
        rows: {
          scorm: 'SCORM', xapi: 'xAPI', cmi5: 'cmi5', lti: 'LTI', video: 'Vídeo MP4', paper: 'Word ou PDF', back: 'De um pacote SCORM de volta a slides editáveis',
        },
      },
      automate: {
        title: 'Automação e IA',
        rows: { script: 'Linha de comando ou API', agent: 'Edição de cursos por agentes de IA, via MCP', model: 'Seu próprio provedor de IA ou um modelo local' },
      },
      missing: {
        title: 'O que o CourseCraft não tem, por enquanto',
        rows: {
          stock: 'Uma biblioteca de imagens e personagens', recording: 'Gravação de tela e simulações de software', panorama: 'Imagens em 360°', review: 'Revisão online em um serviço hospedado', together: 'Vários autores em um curso ao mesmo tempo', support: 'Suporte pago',
        },
      },
    },
    note: 'Verificado em dezembro de 2026. “A maioria” e “Algumas” contam as ferramentas do grupo, então uma delas pode fazer mais ou menos que o grupo. “Nada encontrado” significa que a documentação não menciona o recurso, não que seja impossível. O CourseCraft é um software jovem e ainda não é certificado com LMS comerciais.',
    correct: 'Avise se algo estiver errado',
  },
}
