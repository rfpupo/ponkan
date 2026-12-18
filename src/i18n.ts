export type Language = "pt-BR" | "es-ES" | "en-US";
export type Translate = (key: string) => string;
const dictionary: Record<string, { en: string; es: string }> = {
  "Ponkan não é endossado pela Riot Games e não reflete as opiniões da Riot Games ou de qualquer pessoa oficialmente envolvida na produção ou administração das propriedades da Riot Games. Riot Games e todas as propriedades associadas são marcas comerciais ou registradas da Riot Games, Inc.":
    {
      en: "Ponkan isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.",
      es: "Ponkan no está respaldado por Riot Games y no refleja las opiniones de Riot Games ni de ninguna persona oficialmente involucrada en la producción o gestión de las propiedades de Riot Games. Riot Games y todas las propiedades asociadas son marcas comerciales o registradas de Riot Games, Inc.",
    },
  "Existe uma aplicação interrompida. Os dados foram preservados; a recuperação precisa ser verificada.":
    {
      en: "An application was interrupted. Your data has been preserved; recovery must be verified.",
      es: "Se interrumpió la aplicación de un perfil. Tus datos se conservaron; es necesario verificar la recuperación.",
    },
  "A nuvem mudou de forma inesperada. Recuperação automática interrompida.": {
    en: "Cloud settings changed unexpectedly. Automatic recovery stopped.",
    es: "La configuración en la nube cambió de forma inesperada. Se detuvo la recuperación automática.",
  },
  "As configurações mudaram durante a preparação": {
    en: "Settings changed during preparation",
    es: "La configuración cambió durante la preparación",
  },
  "As configurações da nuvem mudaram durante a operação": {
    en: "Cloud settings changed during the operation",
    es: "La configuración en la nube cambió durante la operación",
  },
  "A nuvem não confirmou o perfil aplicado. Backup preservado.": {
    en: "The cloud did not confirm the applied profile. Backup preserved.",
    es: "La nube no confirmó el perfil aplicado. Se conservó la copia de seguridad.",
  },
  "Falha no registro de recuperação": {
    en: "Recovery record failed",
    es: "Error del registro de recuperación",
  },
  "Outra operação está em andamento.": {
    en: "Another operation is in progress.",
    es: "Hay otra operación en curso.",
  },
  "Ir para": { en: "Go to", es: "Ir a" },
  Copiar: { en: "Copy", es: "Copiar" },
  Colar: { en: "Paste", es: "Pegar" },
  Recortar: { en: "Cut", es: "Cortar" },
  "Selecionar tudo": { en: "Select all", es: "Seleccionar todo" },
  "Código de compartilhamento": { en: "Share code", es: "Código para compartir" },
  "Área de transferência vazia.": { en: "Clipboard is empty.", es: "El portapapeles está vacío." },
  "Não foi possível ler a área de transferência.": {
    en: "Could not read the clipboard.",
    es: "No se pudo leer el portapapeles.",
  },
  "Não foi possível copiar o texto.": {
    en: "Could not copy the text.",
    es: "No se pudo copiar el texto.",
  },
  "Texto grande demais para copiar.": {
    en: "Text is too large to copy.",
    es: "Texto demasiado grande para copiar.",
  },
  "Abrir lixeira": { en: "Open recycle bin", es: "Abrir papelera" },
  "Voltar às configurações": { en: "Back to settings", es: "Volver a configuración" },
  Lixeira: { en: "Recycle bin", es: "Papelera" },
  "Voltar à lixeira": { en: "Back to recycle bin", es: "Volver a la papelera" },
  "Restaurar tudo": { en: "Restore all", es: "Restaurar todo" },
  "Esvaziar lixeira": { en: "Empty recycle bin", es: "Vaciar papelera" },
  "Perfis excluídos": { en: "Deleted profiles", es: "Perfiles eliminados" },
  "Excluído em": { en: "Deleted on", es: "Eliminado el" },
  "Excluir permanentemente": { en: "Delete permanently", es: "Eliminar permanentemente" },
  "A lixeira está vazia": { en: "The recycle bin is empty", es: "La papelera está vacía" },
  "Esta ação é permanente e não pode ser desfeita.": {
    en: "This action is permanent and cannot be undone.",
    es: "Esta acción es permanente y no se puede deshacer.",
  },
  "Perfil movido para a lixeira": {
    en: "Profile moved to recycle bin",
    es: "Perfil movido a la papelera",
  },
  "Perfil restaurado": { en: "Profile restored", es: "Perfil restaurado" },
  "Perfis restaurados": { en: "Profiles restored", es: "Perfiles restaurados" },
  "Perfis excluídos permanentemente": {
    en: "Profiles permanently deleted",
    es: "Perfiles eliminados permanentemente",
  },
  "O perfil será movido para a lixeira.": {
    en: "The profile will be moved to the recycle bin.",
    es: "El perfil se moverá a la papelera.",
  },
  "Perfil restaurado, mas não foi possível salvar a imagem.": {
    en: "Profile restored, but the image could not be saved.",
    es: "Perfil restaurado, pero no se pudo guardar la imagen.",
  },
  Comportamento: { en: "Behavior", es: "Comportamiento" },
  "Iniciar com o Windows": { en: "Start with Windows", es: "Iniciar con Windows" },
  "Iniciar minimizado na bandeja": {
    en: "Start minimized to tray",
    es: "Iniciar minimizado en la bandeja",
  },
  "Continuar em segundo plano ao fechar": {
    en: "Keep running in background when closed",
    es: "Seguir en segundo plano al cerrar",
  },
  Armazenamento: { en: "Storage", es: "Almacenamiento" },
  "Limpar lixeira automaticamente": {
    en: "Automatically clean recycle bin",
    es: "Limpiar papelera automáticamente",
  },
  "Prazo contado a partir da exclusão de cada perfil.": {
    en: "Retention starts when each profile is deleted.",
    es: "El plazo comienza al eliminar cada perfil.",
  },
  Nunca: { en: "Never", es: "Nunca" },
  "1 dia": { en: "1 day", es: "1 día" },
  dias: { en: "days", es: "días" },
  "Aguarde a operação atual terminar.": {
    en: "Wait for the current operation to finish.",
    es: "Espera a que termine la operación actual.",
  },
  "Lixeira indisponível.": { en: "Recycle bin unavailable.", es: "Papelera no disponible." },
  "Registro da lixeira inválido.": {
    en: "Invalid recycle bin record.",
    es: "Registro de papelera no válido.",
  },
  "Pasta de lixeira insegura.": {
    en: "Unsafe recycle bin directory.",
    es: "Carpeta de papelera insegura.",
  },
  "Perfil já existente.": { en: "Profile already exists.", es: "El perfil ya existe." },
  "Perfil ainda ativo.": { en: "Profile is still active.", es: "El perfil aún está activo." },
  "Prazo inválido.": { en: "Invalid retention period.", es: "Plazo no válido." },
  "Preferência inválida.": { en: "Invalid preference.", es: "Preferencia no válida." },
  "Preferências indisponíveis.": {
    en: "Preferences unavailable.",
    es: "Preferencias no disponibles.",
  },
  "Preferências de desktop inválidas.": {
    en: "Invalid desktop preferences.",
    es: "Preferencias de escritorio no válidas.",
  },
  "O aplicativo está encerrando.": {
    en: "The app is shutting down.",
    es: "La aplicación se está cerrando.",
  },
  Importar: { en: "Import", es: "Importar" },
  "Copiar código": { en: "Copy code", es: "Copiar código" },
  "Código copiado": { en: "Code copied", es: "Código copiado" },
  "Aguarde a cópia do código.": {
    en: "Wait for the code to be copied.",
    es: "Espera a que se copie el código.",
  },
  "Importar arquivo (.pkn)": { en: "Import file (.pkn)", es: "Importar archivo (.pkn)" },
  "Importar código": { en: "Import code", es: "Importar código" },
  "Código do perfil": { en: "Profile code", es: "Código del perfil" },
  "Código de perfil inválido ou incompatível.": {
    en: "Invalid or incompatible profile code.",
    es: "Código de perfil no válido o incompatible.",
  },
  "Código não encontrado ou indisponível.": {
    en: "Code not found or unavailable.",
    es: "Código no encontrado o no disponible.",
  },
  "Não foi possível conectar ao is.gd. Tente novamente.": {
    en: "Could not connect to is.gd. Try again.",
    es: "No se pudo conectar a is.gd. Inténtalo de nuevo.",
  },
  "Limite do is.gd atingido. Aguarde um minuto.": {
    en: "is.gd rate limit reached. Wait a minute.",
    es: "Límite de is.gd alcanzado. Espera un minuto.",
  },
  "Perfil grande demais para compartilhar por código.": {
    en: "Profile too large to share by code.",
    es: "Perfil demasiado grande para compartir por código.",
  },
  Compartilhar: { en: "Share", es: "Compartir" },
  "Compartilhar perfil": { en: "Share profile", es: "Compartir perfil" },
  "Como deseja compartilhar o perfil?": {
    en: "How would you like to share the profile?",
    es: "¿Cómo quieres compartir el perfil?",
  },
  "Gerar código de compartilhamento": {
    en: "Generate share code",
    es: "Generar código para compartir",
  },
  "Exportar arquivo (.pkn)": { en: "Export file (.pkn)", es: "Exportar archivo (.pkn)" },
  Sim: { en: "Yes", es: "Sí" },
  Não: { en: "No", es: "No" },
  "Voltar aos perfis": { en: "Back to profiles", es: "Volver a perfiles" },
  "Link de perfil inválido ou incompatível.": {
    en: "Invalid or incompatible profile link.",
    es: "Enlace de perfil no válido o incompatible.",
  },
  "Perfil grande demais para compartilhar por link.": {
    en: "Profile too large to share via link.",
    es: "Perfil demasiado grande para compartir por enlace.",
  },
  "Configuração do link não suportada.": {
    en: "Unsupported link setting.",
    es: "Configuración del enlace no compatible.",
  },
  "Valor de configuração inválido.": {
    en: "Invalid setting value.",
    es: "Valor de configuración no válido.",
  },
  "Configuração de vídeo não suportada.": {
    en: "Unsupported video setting.",
    es: "Configuración de vídeo no compatible.",
  },
  "Configuração de vídeo ausente neste computador.": {
    en: "Video setting is missing on this computer.",
    es: "Falta una configuración de vídeo en este equipo.",
  },
  "Não foi possível autenticar no Riot Client. Verifique sua conta e tente novamente.": {
    en: "Could not authenticate with Riot Client. Check your account and try again.",
    es: "No se pudo autenticar en Riot Client. Comprueba tu cuenta e inténtalo de nuevo.",
  },
  "O acesso ao serviço da Riot foi recusado. Verifique sua conta.": {
    en: "Access to the Riot service was denied. Check your account.",
    es: "Se denegó el acceso al servicio de Riot. Comprueba tu cuenta.",
  },
  "Não foi possível obter a sessão da Riot. Verifique se você está conectado.": {
    en: "Could not obtain the Riot session. Check that you are signed in.",
    es: "No se pudo obtener la sesión de Riot. Comprueba que hayas iniciado sesión.",
  },
  "Muitas solicitações à Riot. Aguarde um momento e tente novamente.": {
    en: "Too many requests to Riot. Wait a moment and try again.",
    es: "Demasiadas solicitudes a Riot. Espera un momento e inténtalo de nuevo.",
  },
  "O serviço da Riot está indisponível no momento. Tente novamente.": {
    en: "The Riot service is currently unavailable. Try again.",
    es: "El servicio de Riot no está disponible en este momento. Inténtalo de nuevo.",
  },
  "O serviço da Riot não aceitou a solicitação. Tente novamente.": {
    en: "The Riot service did not accept the request. Try again.",
    es: "El servicio de Riot no aceptó la solicitud. Inténtalo de nuevo.",
  },
  "Não foi possível concluir a comunicação com a Riot. Tente novamente.": {
    en: "Could not complete communication with Riot. Try again.",
    es: "No se pudo completar la comunicación con Riot. Inténtalo de nuevo.",
  },
  "As configurações mudaram durante o salvamento. Tente novamente.": {
    en: "Settings changed while saving. Try again.",
    es: "La configuración cambió durante el guardado. Inténtalo de nuevo.",
  },
  "Não foi possível encontrar as configurações na nuvem Riot. Tente novamente.": {
    en: "Could not find the Riot cloud settings. Try again.",
    es: "No se encontró la configuración en la nube de Riot. Inténtalo de nuevo.",
  },
  "Feche o VALORANT para carregar o perfil.": {
    en: "Close VALORANT to load the profile.",
    es: "Cierra VALORANT para cargar el perfil.",
  },
  "Não foi possível conectar ao Riot Client. Abra o cliente e verifique sua conexão.": {
    en: "Could not connect to Riot Client. Open it and check your connection.",
    es: "No se pudo conectar a Riot Client. Ábrelo y comprueba tu conexión.",
  },
  "A Riot demorou para responder. Tente novamente.": {
    en: "Riot took too long to respond. Try again.",
    es: "Riot tardó demasiado en responder. Inténtalo de nuevo.",
  },
  "Não foi possível acessar os arquivos. Verifique as permissões e tente novamente.": {
    en: "Could not access files. Check permissions and try again.",
    es: "No se pudo acceder a los archivos. Comprueba los permisos e inténtalo de nuevo.",
  },
  "Não foi possível concluir a operação. Tente novamente.": {
    en: "Could not complete the operation. Try again.",
    es: "No se pudo completar la operación. Inténtalo de nuevo.",
  },
  Restaurar: { en: "Restore", es: "Restaurar" },
  Maximizar: { en: "Maximize", es: "Maximizar" },
  Buscar: { en: "Find", es: "Buscar" },
  "O perfil importado aplicará as configurações locais e os campos de nuvem compatíveis. Dados específicos da conta e do computador serão protegidos.":
    {
      en: "The imported profile applies local settings and compatible cloud fields. Account- and device-specific data are protected.",
      es: "El perfil importado aplicará ajustes locales y campos compatibles de la nube. Los datos específicos de la cuenta y del equipo estarán protegidos.",
    },
  "Importar não altera o jogo. O carregamento exige que a conta de destino tenha configurações locais identificáveis.":
    {
      en: "Importing does not change the game. Loading requires identifiable local settings for the destination account.",
      es: "Importar no cambia el juego. La carga requiere configuración local identificable de la cuenta de destino.",
    },
  "Abra o VALORANT nesta conta ao menos uma vez e feche-o antes de carregar o perfil importado": {
    en: "Open VALORANT on this account at least once and close it before loading the imported profile",
    es: "Abre VALORANT en esta cuenta al menos una vez y ciérralo antes de cargar el perfil importado",
  },
  "Não foi possível identificar a conta de origem no perfil": {
    en: "Could not identify the source account in the profile",
    es: "No se pudo identificar la cuenta de origen en el perfil",
  },
  "Identidade Riot indisponível": {
    en: "Riot identity unavailable",
    es: "Identidad Riot no disponible",
  },
  "Exportar (.pkn)": { en: "Export (.pkn)", es: "Exportar (.pkn)" },
  "Importar perfil": { en: "Import profile", es: "Importar perfil" },
  "Exportar perfil": { en: "Export profile", es: "Exportar perfil" },
  "Perfil importado": { en: "Profile imported", es: "Perfil importado" },
  "Perfil exportado": { en: "Profile exported", es: "Perfil exportado" },
  "Autor (opcional)": { en: "Author (optional)", es: "Autor (opcional)" },
  "Descrição (opcional)": { en: "Description (optional)", es: "Descripción (opcional)" },
  "Perfil importado, mas não foi possível salvar a imagem.": {
    en: "Profile imported, but the image could not be saved.",
    es: "Perfil importado, pero no se pudo guardar la imagen.",
  },
  "Já existe um perfil semelhante. Será criada uma cópia independente.": {
    en: "A similar profile already exists. An independent copy will be created.",
    es: "Ya existe un perfil similar. Se creará una copia independiente.",
  },
  "Edições manuais detectadas e validadas.": {
    en: "Manual edits detected and validated.",
    es: "Ediciones manuales detectadas y validadas.",
  },
  "O arquivo inclui dados originais de configuração e pode conter identificadores da conta e do computador. Compartilhe somente com pessoas de confiança.":
    {
      en: "The file contains original settings and may contain account and computer identifiers. Share only with people you trust.",
      es: "El archivo incluye datos originales y puede contener identificadores de la cuenta y del equipo. Compártelo solo con personas de confianza.",
    },
  "Formato .pkn incompatível": { en: "Incompatible .pkn format", es: "Formato .pkn incompatible" },
  "Arquivo .pkn inválido": { en: "Invalid .pkn file", es: "Archivo .pkn no válido" },
  "Arquivo .pkn muito grande": { en: ".pkn file too large", es: "Archivo .pkn demasiado grande" },
  "Arquivo modificado ou corrompido": {
    en: "Modified or corrupted file",
    es: "Archivo modificado o dañado",
  },
  "Manifesto de integridade inválido": {
    en: "Invalid integrity manifest",
    es: "Manifiesto de integridad no válido",
  },
  "settings.json contém campos alterados sem mapeamento validado": {
    en: "settings.json contains changes without a validated mapping",
    es: "settings.json contiene cambios sin mapeo validado",
  },
  Início: {
    en: "Home",
    es: "Inicio",
  },
  Perfis: {
    en: "Profiles",
    es: "Perfiles",
  },
  Loja: {
    en: "Store",
    es: "Tienda",
  },
  PERFIS: {
    en: "PROFILES",
    es: "PERFILES",
  },
  Configurações: {
    en: "Settings",
    es: "Configuración",
  },
  Sobre: {
    en: "About",
    es: "Acerca de",
  },
  "Voltar ao início": {
    en: "Back to home",
    es: "Volver al inicio",
  },
  "Navegação principal": {
    en: "Main navigation",
    es: "Navegación principal",
  },
  "Informações dos perfis": {
    en: "Profile information",
    es: "Información de perfiles",
  },
  "Nenhum perfil salvo": {
    en: "No saved profiles",
    es: "Ningún perfil guardado",
  },
  "1 perfil salvo": {
    en: "1 saved profile",
    es: "1 perfil guardado",
  },
  "perfis salvos": {
    en: "saved profiles",
    es: "perfiles guardados",
  },
  favorito: {
    en: "favorite",
    es: "favorito",
  },
  favoritos: {
    en: "favorites",
    es: "favoritos",
  },
  "Último salvo:": {
    en: "Last saved:",
    es: "Último guardado:",
  },
  "Nenhum perfil por aqui...": {
    en: "No profiles here yet...",
    es: "Todavía no hay perfiles...",
  },
  "Novo perfil": {
    en: "New profile",
    es: "Nuevo perfil",
  },
  "A importação .pkn ainda não está disponível": {
    en: ".pkn import is not available yet",
    es: "La importación .pkn aún no está disponible",
  },
  "Importar (.pkn)": {
    en: "Import (.pkn)",
    es: "Importar (.pkn)",
  },
  "Buscar perfil": {
    en: "Search profiles",
    es: "Buscar perfiles",
  },
  "Buscar perfil...": {
    en: "Search profiles...",
    es: "Buscar perfiles...",
  },
  "Ordenar perfis": {
    en: "Sort profiles",
    es: "Ordenar perfiles",
  },
  "Nome (A – Z)": {
    en: "Name (A – Z)",
    es: "Nombre (A – Z)",
  },
  "Nome (Z – A)": {
    en: "Name (Z – A)",
    es: "Nombre (Z – A)",
  },
  "Mais recentes": {
    en: "Most recent",
    es: "Más recientes",
  },
  "Perfis salvos": {
    en: "Saved profiles",
    es: "Perfiles guardados",
  },
  "Nenhum perfil encontrado.": {
    en: "No profiles found.",
    es: "No se encontraron perfiles.",
  },
  "Perfil atual confirmado": {
    en: "Current profile confirmed",
    es: "Perfil actual confirmado",
  },
  "Configurações atuais correspondem ao perfil": {
    en: "Current settings match this profile",
    es: "La configuración actual coincide con el perfil",
  },
  Aplicar: { en: "Apply", es: "Aplicar" },
  Carregar: {
    en: "Load",
    es: "Cargar",
  },
  "Salvar alterações": {
    en: "Save changes",
    es: "Guardar cambios",
  },
  "Salvar alterações em": {
    en: "Save changes to",
    es: "Guardar cambios en",
  },
  "Configurações correspondentes": {
    en: "Matching settings",
    es: "Configuración coincidente",
  },
  Desfavoritar: {
    en: "Unfavorite",
    es: "Quitar de favoritos",
  },
  "Perfil favoritado": { en: "Profile favorited", es: "Perfil añadido a favoritos" },
  Favoritar: {
    en: "Favorite",
    es: "Añadir a favoritos",
  },
  "Remover dos favoritos": {
    en: "Remove from favorites",
    es: "Quitar de favoritos",
  },
  "Opções de": {
    en: "Options for",
    es: "Opciones de",
  },
  Renomear: {
    en: "Rename",
    es: "Renombrar",
  },
  "Alterar imagem": {
    en: "Change image",
    es: "Cambiar imagen",
  },
  "Remover imagem": {
    en: "Remove image",
    es: "Eliminar imagen",
  },
  Excluir: {
    en: "Delete",
    es: "Eliminar",
  },
  Aparência: {
    en: "Appearance",
    es: "Apariencia",
  },
  Escuro: {
    en: "Dark",
    es: "Oscuro",
  },
  Claro: {
    en: "Light",
    es: "Claro",
  },
  Sistema: {
    en: "System",
    es: "Sistema",
  },
  Idioma: {
    en: "Language",
    es: "Idioma",
  },
  "Confirmar antes de carregar": {
    en: "Confirm before loading",
    es: "Confirmar antes de cargar",
  },
  "Confirmar antes de sobrescrever": {
    en: "Confirm before overwriting",
    es: "Confirmar antes de sobrescribir",
  },
  "Backup automático": {
    en: "Automatic backup",
    es: "Copia de seguridad automática",
  },
  "Cria uma cópia das configurações atuais antes de carregar outro perfil.": {
    en: "Keeps a copy of current settings before loading another profile.",
    es: "Guarda una copia de la configuración actual antes de cargar otro perfil.",
  },
  Geral: {
    en: "General",
    es: "General",
  },
  Segurança: {
    en: "Safety",
    es: "Seguridad",
  },
  Sobrescrever: {
    en: "Overwrite",
    es: "Sobrescribir",
  },
  "As configurações atuais substituirão o perfil salvo.": {
    en: "Current settings will replace the saved profile.",
    es: "La configuración actual sustituirá al perfil guardado.",
  },
  Cancelar: {
    en: "Cancel",
    es: "Cancelar",
  },
  Salvar: {
    en: "Save",
    es: "Guardar",
  },
  "Renomear perfil": {
    en: "Rename profile",
    es: "Renombrar perfil",
  },
  "Salvar perfil": {
    en: "Save profile",
    es: "Guardar perfil",
  },
  "Nome do perfil": {
    en: "Profile name",
    es: "Nombre del perfil",
  },
  "As configurações atuais serão substituídas. Um backup será criado automaticamente.": {
    en: "Current settings will be replaced. A backup will be created automatically.",
    es: "La configuración actual se sustituirá. Se creará una copia de seguridad automáticamente.",
  },
  "As configurações atuais serão substituídas sem criar um backup permanente.": {
    en: "Current settings will be replaced without creating a permanent backup.",
    es: "La configuración actual se sustituirá sin crear una copia de seguridad permanente.",
  },
  "O perfil deixará de aparecer na lista.": {
    en: "The profile will no longer appear in the list.",
    es: "El perfil dejará de aparecer en la lista.",
  },
  Versão: {
    en: "Version",
    es: "Versión",
  },
  "Gerenciador de perfis do VALORANT.": {
    en: "VALORANT profile manager.",
    es: "Gestor de perfiles de VALORANT.",
  },
  "Nome atualizado": {
    en: "Name updated",
    es: "Nombre actualizado",
  },
  "Perfil salvo": {
    en: "Profile saved",
    es: "Perfil guardado",
  },
  "Perfil carregado": {
    en: "Profile loaded",
    es: "Perfil cargado",
  },
  "Perfil atualizado": {
    en: "Profile updated",
    es: "Perfil actualizado",
  },
  "Perfil excluído": {
    en: "Profile deleted",
    es: "Perfil eliminado",
  },
  Minimizar: {
    en: "Minimize",
    es: "Minimizar",
  },
  Fechar: {
    en: "Close",
    es: "Cerrar",
  },
  "Escolha uma imagem PNG, JPEG ou WebP de até 10 MB.": {
    en: "Choose a PNG, JPEG or WebP image up to 10 MB.",
    es: "Elige una imagen PNG, JPEG o WebP de hasta 10 MB.",
  },
  "Não foi possível preparar a imagem.": {
    en: "Could not prepare the image.",
    es: "No se pudo preparar la imagen.",
  },
  "Falha ao acessar arquivos": {
    en: "Could not access files",
    es: "No se pudo acceder a los archivos",
  },
  "AppData não encontrado": {
    en: "AppData not found",
    es: "AppData no encontrado",
  },
  "Nome de perfil inválido": {
    en: "Invalid profile name",
    es: "Nombre de perfil no válido",
  },
  "Feche o VALORANT antes de continuar": {
    en: "Close VALORANT before continuing",
    es: "Cierra VALORANT antes de continuar",
  },
  "Link simbólico em configurações": {
    en: "Symbolic link in settings",
    es: "Enlace simbólico en la configuración",
  },
  "Configurações locais não encontradas": {
    en: "Local settings not found",
    es: "Configuración local no encontrada",
  },
  "Pasta de destino já existe": {
    en: "Destination folder already exists",
    es: "La carpeta de destino ya existe",
  },
  "Arquivos restaurados diferem do perfil": {
    en: "Restored files differ from the profile",
    es: "Los archivos restaurados difieren del perfil",
  },
  "Lista de perfis danificada": {
    en: "Corrupted profile list",
    es: "Lista de perfiles dañada",
  },
  "Caminho inválido": {
    en: "Invalid path",
    es: "Ruta no válida",
  },
  "Identificador inválido": {
    en: "Invalid identifier",
    es: "Identificador no válido",
  },
  "Perfil não encontrado": {
    en: "Profile not found",
    es: "Perfil no encontrado",
  },
  "Perfil da nuvem vazio": {
    en: "Empty cloud profile",
    es: "Perfil de la nube vacío",
  },
  "Arquivos locais ausentes": {
    en: "Local files missing",
    es: "Faltan archivos locales",
  },
  "Configurações da nuvem vazias": {
    en: "Empty cloud settings",
    es: "Configuración de la nube vacía",
  },
  "Já existe um perfil com esse nome": {
    en: "A profile with this name already exists",
    es: "Ya existe un perfil con ese nombre",
  },
  "Nome já utilizado": {
    en: "Name already in use",
    es: "Nombre ya utilizado",
  },
  "Pasta de configurações do VALORANT não encontrada": {
    en: "VALORANT settings folder not found",
    es: "Carpeta de configuración de VALORANT no encontrada",
  },
  "Pasta de configuração inválida": {
    en: "Invalid settings folder",
    es: "Carpeta de configuración no válida",
  },
  "Abra e entre no Riot Client": {
    en: "Open and sign in to Riot Client",
    es: "Abre e inicia sesión en Riot Client",
  },
  "Sessão Riot inválida": {
    en: "Invalid Riot session",
    es: "Sesión de Riot no válida",
  },
  "Porta Riot inválida": {
    en: "Invalid Riot port",
    es: "Puerto de Riot no válido",
  },
  "Falha ao conectar ao Riot Client": {
    en: "Could not connect to Riot Client",
    es: "No se pudo conectar a Riot Client",
  },
  "Riot Client indisponível": {
    en: "Riot Client unavailable",
    es: "Riot Client no disponible",
  },
  "Riot Client sem sessão válida": {
    en: "Riot Client has no valid session",
    es: "Riot Client no tiene una sesión válida",
  },
  "Token de acesso não disponível": {
    en: "Access token unavailable",
    es: "Token de acceso no disponible",
  },
  "Token Riot não disponível": {
    en: "Riot token unavailable",
    es: "Token de Riot no disponible",
  },
  "Falha na comunicação com a Riot": {
    en: "Riot communication failed",
    es: "Error de comunicación con Riot",
  },
  "Não foi possível consultar a nuvem Riot": {
    en: "Could not read Riot cloud settings",
    es: "No se pudo consultar la nube de Riot",
  },
  "A Riot recusou a consulta": {
    en: "Riot rejected the request",
    es: "Riot rechazó la consulta",
  },
  "Resposta da Riot inválida": {
    en: "Invalid Riot response",
    es: "Respuesta de Riot no válida",
  },
  "Nuvem Riot retornou configurações vazias": {
    en: "Riot cloud returned empty settings",
    es: "La nube de Riot devolvió una configuración vacía",
  },
  "Backup da nuvem vazio": {
    en: "Empty cloud backup",
    es: "Copia de seguridad de la nube vacía",
  },
  "Não foi possível salvar na nuvem Riot": {
    en: "Could not save to Riot cloud",
    es: "No se pudo guardar en la nube de Riot",
  },
  "A Riot recusou a restauração": {
    en: "Riot rejected the restore",
    es: "Riot rechazó la restauración",
  },
  "A nuvem não confirmou o perfil restaurado": {
    en: "Cloud did not confirm restored profile",
    es: "La nube no confirmó el perfil restaurado",
  },
  "Recuperação da nuvem falhou": {
    en: "Cloud recovery failed",
    es: "Error de recuperación de la nube",
  },
  // LOJA (interface sintética de dev)
  "Diária": { en: "Daily", es: "Diaria" },
  "Acessórios": { en: "Accessories", es: "Accesorios" },
  "Mercado Noturno": { en: "Night Market", es: "Mercado Nocturno" },
  "VALORANT Points": { en: "VALORANT Points", es: "VALORANT Points" },
  "Radianite Points": { en: "Radianite Points", es: "Puntos Radianite" },
  "Kingdom Credits": { en: "Kingdom Credits", es: "Créditos Kingdom" },
  "Atualizar": { en: "Refresh", es: "Actualizar" },
  "Ofertas atualizadas": { en: "Offers refreshed", es: "Ofertas actualizadas" },
  "Edição Select": { en: "Select Edition", es: "Edición Select" },
  "Edição Deluxe": { en: "Deluxe Edition", es: "Edición Deluxe" },
  "Edição Premium": { en: "Premium Edition", es: "Edición Premium" },
  "Edição Exclusive": { en: "Exclusive Edition", es: "Edición Exclusive" },
  "Edição Ultra": { en: "Ultra Edition", es: "Edición Ultra" },
  "Renova em": { en: "Refreshes in", es: "Se renueva en" },
  "Termina em": { en: "Ends in", es: "Termina en" },
  "Skin": { en: "Skin", es: "Skin" },
  "Chaveiro": { en: "Gun Buddy", es: "Amuleto" },
  "Spray": { en: "Spray", es: "Grafiti" },
  "Card": { en: "Player Card", es: "Tarjeta" },
  "Título": { en: "Title", es: "Título" },
  "Variantes": { en: "Variants", es: "Variantes" },
  "Vertical": { en: "Vertical", es: "Vertical" },
  "Horizontal": { en: "Horizontal", es: "Horizontal" },
  "Avatar": { en: "Avatar", es: "Avatar" },
  "Origem": { en: "Origin", es: "Origen" },
  "Coleção": { en: "Collection", es: "Colección" },
  "Nível": { en: "Level", es: "Nivel" },
  "Níveis e aprimoramentos": { en: "Levels & upgrades", es: "Niveles y mejoras" },
  "Base": { en: "Base", es: "Base" },
  "Efeitos visuais": { en: "Visual effects", es: "Efectos visuales" },
  "Animação": { en: "Animation", es: "Animación" },
  "Finalizador": { en: "Finisher", es: "Remate" },
  "Contador de abates": { en: "Kill counter", es: "Contador de bajas" },
  "Efeitos sonoros": { en: "Sound effects", es: "Efectos de sonido" },
  "Saldo disponível": { en: "Available balance", es: "Saldo disponible" },
  "Saldo insuficiente": { en: "Insufficient balance", es: "Saldo insuficiente" },
  "Saldo após compra": { en: "Balance after purchase", es: "Saldo tras la compra" },
  "Estimativa hipotética — nenhuma compra é realizada": { en: "Hypothetical estimate — no purchase is made", es: "Estimación hipotética: no se realiza ninguna compra" },
  "Ver demonstração": { en: "Watch showcase", es: "Ver demostración" },
  "Voltar à imagem": { en: "Back to image", es: "Volver a la imagen" },
  "Não foi possível reproduzir a demonstração": { en: "Could not play the showcase", es: "No se pudo reproducir la demostración" },
  "Link da demonstração copiado": { en: "Showcase link copied", es: "Enlace de demostración copiado" },
  "Copia o link do vídeo oficial": { en: "Copies the official video link", es: "Copia el enlace del vídeo oficial" },
  "Visualizações do card": { en: "Card views", es: "Vistas de la tarjeta" },
  "Detalhes do item": { en: "Item details", es: "Detalles del artículo" },
  "Não foi possível copiar o link": { en: "Could not copy the link", es: "No se pudo copiar el enlace" },
  "Copiar Riot ID": { en: "Copy Riot ID", es: "Copiar Riot ID" },
  Copiado: { en: "Copied", es: "Copiado" },
  "Oferta do Mercado Noturno": { en: "Night Market offer", es: "Oferta del Mercado Nocturno" },
  "Mercado Noturno indisponível": { en: "Night Market unavailable", es: "Mercado Nocturno no disponible" },
  "O Mercado Noturno não está disponível no momento.": { en: "The Night Market is not available right now.", es: "El Mercado Nocturno no está disponible en este momento." },
  "Carregando ofertas…": { en: "Loading offers…", es: "Cargando ofertas…" },
  "Atualizando…": { en: "Refreshing…", es: "Actualizando…" },
  "Não foi possível carregar a Loja": { en: "Could not load the Store", es: "No se pudo cargar la Tienda" },
  "Falha na comunicação com a Loja": { en: "Store communication failure", es: "Fallo de comunicación con la Tienda" },
  "Sessão indisponível": { en: "Session unavailable", es: "Sesión no disponible" },
  "Falha na autenticação": { en: "Authentication failure", es: "Fallo de autenticación" },
  "Resposta inesperada do serviço": { en: "Unexpected service response", es: "Respuesta inesperada del servicio" },
  "Tentar novamente": { en: "Try again", es: "Reintentar" },
  "Dados expirados": { en: "Data expired", es: "Datos caducados" },
  "Ofertas expiradas": { en: "Offers expired", es: "Ofertas caducadas" },
  "Atualize para ver as ofertas atuais.": { en: "Refresh to see the current offers.", es: "Actualiza para ver las ofertas actuales." },
  "Item desconhecido": { en: "Unknown item", es: "Artículo desconocido" },
  "Cosmético indisponível": { en: "Cosmetic unavailable", es: "Cosmético no disponible" },
  "Região": { en: "Region", es: "Región" },
  "Consulta real desativada neste ambiente.": { en: "Real queries are disabled in this environment.", es: "Las consultas reales están desactivadas en este entorno." },

  // Revisão PERFIS 18/12/2026 — aplicação por origem (A3/A16)
  "Restauração integral do backup na conta de origem. Os arquivos desta conta e os arquivos globais serão restaurados; outras contas não são afetadas.": {
    en: "Full backup restore on the source account. This account's files and the global files will be restored; other accounts are not affected.",
    es: "Restauración integral de la copia de seguridad en la cuenta de origen. Se restaurarán los archivos de esta cuenta y los archivos globales; las demás cuentas no se ven afectadas.",
  },
  "Este perfil foi capturado em outra conta. A aplicação será uma transferência mesclada: as configurações portáteis são mescladas e os dados específicos desta máquina e conta são preservados.": {
    en: "This profile was captured on another account. Applying it is a merged transfer: portable settings are merged and this machine's and account's specific data are preserved.",
    es: "Este perfil se capturó en otra cuenta. La aplicación será una transferencia combinada: se combinan las configuraciones portátiles y se preservan los datos específicos de esta máquina y cuenta.",
  },
  "Este perfil veio de um código compartilhado. Aplica apenas o subconjunto compartilhável de configurações; resolução e modo de exibição não são incluídos e permanecem como estão.": {
    en: "This profile came from a shared code. It applies only the shareable subset of settings; resolution and display mode are not included and stay as they are.",
    es: "Este perfil proviene de un código compartido. Aplica solo el subconjunto compartible de configuraciones; la resolución y el modo de pantalla no se incluyen y permanecen como están.",
  },
  "Um backup das configurações atuais será criado automaticamente antes de aplicar.": {
    en: "A backup of the current settings will be created automatically before applying.",
    es: "Se creará automáticamente una copia de seguridad de las configuraciones actuales antes de aplicar.",
  },
  "Nenhum backup permanente será criado antes de aplicar.": {
    en: "No permanent backup will be created before applying.",
    es: "No se creará ninguna copia de seguridad permanente antes de aplicar.",
  },
  "Resolução incluída:": { en: "Included resolution:", es: "Resolución incluida:" },
  "Inclui resolução e modo de exibição da máquina de origem.": {
    en: "Includes the source machine's resolution and display mode.",
    es: "Incluye la resolución y el modo de pantalla de la máquina de origen.",
  },

  // Revisão PERFIS — preview de importação rico (A7/A8)
  "Código compartilhado": { en: "Shared code", es: "Código compartido" },
  "Arquivo .pkn": { en: ".pkn file", es: "Archivo .pkn" },
  "Subconjunto de configurações; resolução e modo de exibição não são incluídos.": {
    en: "Subset of settings; resolution and display mode are not included.",
    es: "Subconjunto de configuraciones; la resolución y el modo de pantalla no se incluyen.",
  },
  "Configurações incluídas": { en: "Included settings", es: "Configuraciones incluidas" },
  "campos de nuvem": { en: "cloud fields", es: "campos de nube" },
  "campos de vídeo": { en: "video fields", es: "campos de vídeo" },
  Categorias: { en: "Categories", es: "Categorías" },
  Mira: { en: "Crosshair", es: "Mira" },
  Áudio: { en: "Audio", es: "Audio" },
  Vídeo: { en: "Video", es: "Vídeo" },
  Controles: { en: "Controls", es: "Controles" },
  "Inclui atalhos de teclado": { en: "Includes keyboard bindings", es: "Incluye atajos de teclado" },
  Resolução: { en: "Resolution", es: "Resolución" },
  "Modo de exibição": { en: "Display mode", es: "Modo de pantalla" },
  "Tela cheia": { en: "Fullscreen", es: "Pantalla completa" },
  "Tela cheia em janela": { en: "Windowed fullscreen", es: "Pantalla completa en ventana" },
  Janela: { en: "Windowed", es: "Ventana" },
  "Campos excluídos": { en: "Excluded fields", es: "Campos excluidos" },
  "Perfil semelhante": { en: "Similar profile", es: "Perfil similar" },
  "Será criada uma cópia independente.": {
    en: "An independent copy will be created.",
    es: "Se creará una copia independiente.",
  },

  // Revisão PERFIS — compartilhamento transparente (A10/A11)
  "O link do is.gd é público e permanente: qualquer pessoa com o código pode acessar as configurações. Não há criptografia nem expiração.": {
    en: "The is.gd link is public and permanent: anyone with the code can access the settings. There is no encryption or expiration.",
    es: "El enlace de is.gd es público y permanente: cualquier persona con el código puede acceder a las configuraciones. No hay cifrado ni caducidad.",
  },
  "Copiar código offline": { en: "Copy offline code", es: "Copiar código sin conexión" },
  "Código offline copiado": { en: "Offline code copied", es: "Código sin conexión copiado" },
  "Copia o código completo sem usar a internet.": {
    en: "Copies the full code without using the internet.",
    es: "Copia el código completo sin usar internet.",
  },
  "Publica o código no is.gd (link público e permanente).": {
    en: "Publishes the code on is.gd (public, permanent link).",
    es: "Publica el código en is.gd (enlace público y permanente).",
  },
  "Resolução e modo de exibição nunca são incluídos.": {
    en: "Resolution and display mode are never included.",
    es: "La resolución y el modo de pantalla nunca se incluyen.",
  },
  "Link público e permanente. Compartilhe apenas com pessoas de confiança.": {
    en: "Public, permanent link. Share only with people you trust.",
    es: "Enlace público y permanente. Comparte solo con personas de confianza.",
  },

  // Revisão PERFIS — recuperação assistida (N01/N02)
  "Recuperação de aplicação": { en: "Apply recovery", es: "Recuperación de aplicación" },
  "A aplicação foi interrompida antes de substituir as configurações. O backup anterior pode ser restaurado.": {
    en: "The apply was interrupted before replacing the settings. The previous backup can be restored.",
    es: "La aplicación se interrumpió antes de reemplazar las configuraciones. Se puede restaurar la copia de seguridad anterior.",
  },
  "A aplicação foi interrompida após gravar as novas configurações. A aplicação pode ser concluída com segurança.": {
    en: "The apply was interrupted after writing the new settings. The apply can be completed safely.",
    es: "La aplicación se interrumpió después de escribir las nuevas configuraciones. La aplicación puede completarse de forma segura.",
  },
  "A aplicação foi interrompida e o estado não pôde ser determinado com segurança. Escolha uma ação; nada será apagado automaticamente.": {
    en: "The apply was interrupted and the state could not be determined safely. Choose an action; nothing will be deleted automatically.",
    es: "La aplicación se interrumpió y el estado no pudo determinarse con seguridad. Elige una acción; nada se borrará automáticamente.",
  },
  "O registro de recuperação está inválido. Os dados preservados podem ser colocados em quarentena; nada será apagado.": {
    en: "The recovery record is invalid. The preserved data can be quarantined; nothing will be deleted.",
    es: "El registro de recuperación no es válido. Los datos preservados pueden ponerse en cuarentena; nada se borrará.",
  },
  "Configurações locais": { en: "Local settings", es: "Configuraciones locales" },
  presentes: { en: "present", es: "presentes" },
  ausentes: { en: "missing", es: "ausentes" },
  Backup: { en: "Backup", es: "Copia de seguridad" },
  disponível: { en: "available", es: "disponible" },
  indisponível: { en: "unavailable", es: "no disponible" },
  "Restaurar backup anterior": { en: "Restore previous backup", es: "Restaurar copia anterior" },
  "Concluir aplicação": { en: "Complete apply", es: "Completar aplicación" },
  "Colocar em quarentena": { en: "Quarantine", es: "Poner en cuarentena" },
  "Mais tarde": { en: "Later", es: "Más tarde" },
  "Recuperação concluída": { en: "Recovery completed", es: "Recuperación completada" },
  "O registro inválido e os dados associados serão movidos para uma pasta de quarentena. Nada será apagado; os dados são preservados.": {
    en: "The invalid record and associated data will be moved to a quarantine folder. Nothing will be deleted; the data is preserved.",
    es: "El registro no válido y los datos asociados se moverán a una carpeta de cuarentena. Nada se borrará; los datos se preservan.",
  },
  "Confirmar quarentena": { en: "Confirm quarantine", es: "Confirmar cuarentena" },

  // Revisão PERFIS — indicador de perfil ativo (A12/A14)
  "A nuvem corresponde ao perfil, mas os arquivos locais divergem.": {
    en: "The cloud matches the profile, but the local files differ.",
    es: "La nube coincide con el perfil, pero los archivos locales difieren.",
  },
  "As configurações atuais não correspondem ao perfil.": {
    en: "The current settings do not match the profile.",
    es: "Las configuraciones actuales no coinciden con el perfil.",
  },
  "Não foi possível verificar este perfil.": {
    en: "This profile could not be verified.",
    es: "No se pudo verificar este perfil.",
  },
  "Verificação indisponível: jogo aberto ou sessão Riot indisponível.": {
    en: "Verification unavailable: game running or Riot session unavailable.",
    es: "Verificación no disponible: juego abierto o sesión de Riot no disponible.",
  },
  "Operação em andamento.": { en: "Operation in progress.", es: "Operación en curso." },

  // Revisão PERFIS — avatar resiliente (A6)
  "Não foi possível salvar a imagem: o armazenamento local está cheio.": {
    en: "Could not save the image: local storage is full.",
    es: "No se pudo guardar la imagen: el almacenamiento local está lleno.",
  },

  // Modais de PERFIS — implementação definitiva (18/12/2026)
  "Suas configurações serão atualizadas com as deste perfil.": {
    en: "Your settings will be updated with this profile's settings.",
    es: "Tus configuraciones se actualizarán con las de este perfil.",
  },
  Descrição: { en: "Description", es: "Descripción" },
  "Gerar link": { en: "Generate link", es: "Generar enlace" },
  "Público · Não expira": { en: "Public · Never expires", es: "Público · No caduca" },
  "Mais completo, salvo no computador": {
    en: "More complete, saved to this computer",
    es: "Más completo, guardado en este equipo",
  },
  "Sem publicar na internet": {
    en: "Without publishing to the internet",
    es: "Sin publicar en internet",
  },
  "O link gerado é público e não expira. Compartilhe apenas com pessoas de confiança.": {
    en: "The generated link is public and never expires. Share it only with people you trust.",
    es: "El enlace generado es público y no caduca. Compártelo solo con personas de confianza.",
  },
  "Compartilhe seu perfil": { en: "Share your profile", es: "Comparte tu perfil" },
  "Não inclui:": { en: "Does not include:", es: "No incluye:" },
  "resolução, modo de exibição, monitor, taxa de atualização e atalhos personalizados.": {
    en: "resolution, display mode, monitor, refresh rate and custom key bindings.",
    es: "resolución, modo de pantalla, monitor, frecuencia de actualización y atajos personalizados.",
  },
  "Recuperar configurações": { en: "Recover settings", es: "Recuperar configuraciones" },
  "A aplicação do perfil foi interrompida.": {
    en: "Applying the profile was interrupted.",
    es: "La aplicación del perfil se interrumpió.",
  },
  "Escolha quais configurações deseja manter.": {
    en: "Choose which settings you want to keep.",
    es: "Elige qué configuraciones deseas conservar.",
  },
  "Restaurar configurações anteriores": {
    en: "Restore previous settings",
    es: "Restaurar configuraciones anteriores",
  },
  "Voltar às configurações de antes da aplicação.": {
    en: "Go back to the settings from before applying.",
    es: "Volver a las configuraciones de antes de la aplicación.",
  },
  "Manter configurações atuais": {
    en: "Keep current settings",
    es: "Mantener configuraciones actuales",
  },
  "Continuar com as configurações que estão no jogo.": {
    en: "Continue with the settings currently in the game.",
    es: "Continuar con las configuraciones que están en el juego.",
  },
  "Finalizar a aplicação com as configurações já gravadas.": {
    en: "Finish applying with the settings already written.",
    es: "Finalizar la aplicación con las configuraciones ya guardadas.",
  },
  "Recuperação pendente": { en: "Recovery pending", es: "Recuperación pendiente" },
  "Não foi possível recuperar suas configurações.": {
    en: "Your settings could not be recovered.",
    es: "No se pudieron recuperar tus configuraciones.",
  },
  "Tente novamente para voltar a usar seus perfis.": {
    en: "Try again to use your profiles again.",
    es: "Inténtalo de nuevo para volver a usar tus perfiles.",
  },
  "Verificar se a recuperação já pode ser concluída.": {
    en: "Check whether recovery can be completed now.",
    es: "Comprobar si la recuperación ya se puede completar.",
  },
  "Como resolver?": { en: "How to fix it?", es: "¿Cómo resolverlo?" },
  "Veja o que fazer se o problema continuar.": {
    en: "See what to do if the problem continues.",
    es: "Mira qué hacer si el problema continúa.",
  },
  "Como voltar a usar seus perfis": {
    en: "How to use your profiles again",
    es: "Cómo volver a usar tus perfiles",
  },
  "Feche o VALORANT": { en: "Close VALORANT", es: "Cierra VALORANT" },
  "Mantenha o Riot Client aberto e conectado.": {
    en: "Keep the Riot Client open and signed in.",
    es: "Mantén el Riot Client abierto y conectado.",
  },
  "Clique em Tentar novamente": {
    en: "Click Try again",
    es: "Haz clic en Reintentar",
  },
  "O app vai verificar suas configurações.": {
    en: "The app will check your settings.",
    es: "La app comprobará tus configuraciones.",
  },
  "Se ainda não funcionar": {
    en: "If it still does not work",
    es: "Si todavía no funciona",
  },
  "Copie as informações do erro para pedir ajuda.": {
    en: "Copy the error details to ask for help.",
    es: "Copia la información del error para pedir ayuda.",
  },
  "Copiar informações do erro": {
    en: "Copy error details",
    es: "Copiar información del error",
  },
  "Informações copiadas": { en: "Details copied", es: "Información copiada" },
  "Ainda não foi possível: o VALORANT está aberto.": {
    en: "Not possible yet: VALORANT is open.",
    es: "Aún no se pudo: VALORANT está abierto.",
  },
  "Ainda não foi possível: não foi possível conectar ao Riot Client.": {
    en: "Not possible yet: could not connect to the Riot Client.",
    es: "Aún no se pudo: no se pudo conectar al Riot Client.",
  },
  "Ainda não foi possível: a conta Riot mudou depois da interrupção.": {
    en: "Not possible yet: the Riot account changed after the interruption.",
    es: "Aún no se pudo: la cuenta de Riot cambió después de la interrupción.",
  },
  "Ainda não foi possível verificar as configurações na nuvem.": {
    en: "Could not check the settings in the cloud yet.",
    es: "Aún no se pudieron verificar las configuraciones en la nube.",
  },
  "Ainda não foi possível: as configurações do jogo mudaram depois da interrupção.": {
    en: "Not possible yet: the game settings changed after the interruption.",
    es: "Aún no se pudo: las configuraciones del juego cambiaron después de la interrupción.",
  },
  "Ainda não foi possível: a nuvem está em um estado diferente do esperado.": {
    en: "Not possible yet: the cloud is in an unexpected state.",
    es: "Aún no se pudo: la nube está en un estado diferente al esperado.",
  },
  "Ainda não foi possível concluir a verificação. Tente novamente.": {
    en: "Could not complete the check yet. Try again.",
    es: "Aún no se pudo completar la verificación. Inténtalo de nuevo.",
  },
  "Guardar dados em quarentena": {
    en: "Store recovery data in quarantine",
    es: "Guardar datos en cuarentena",
  },
  "Se nada funcionar, guarde os dados da recuperação em quarentena. As configurações atuais do jogo não são alteradas.":
    {
      en: "If nothing works, store the recovery data in quarantine. The current game settings are not changed.",
      es: "Si nada funciona, guarda los datos de recuperación en cuarentena. Las configuraciones actuales del juego no se modifican.",
    },
  "Guardar dados em quarentena?": {
    en: "Store recovery data in quarantine?",
    es: "¿Guardar datos en cuarentena?",
  },
  "Os dados da recuperação serão movidos para uma pasta separada e mantidos. As configurações atuais do jogo não serão alteradas.":
    {
      en: "Recovery data will be moved to a separate folder and kept. The current game settings will not be changed.",
      es: "Los datos de recuperación se moverán a una carpeta separada y se conservarán. Las configuraciones actuales del juego no se modificarán.",
    },
  "Guardar em quarentena": { en: "Store in quarantine", es: "Guardar en cuarentena" },
  "As configurações atuais do jogo não foram encontradas.": {
    en: "The current game settings could not be found.",
    es: "No se encontraron las configuraciones actuales del juego.",
  },
  "A nuvem não está coerente com as configurações que estão no jogo. Tente novamente ou restaure as configurações anteriores.": {
    en: "The cloud does not match the settings currently in the game. Try again or restore the previous settings.",
    es: "La nube no coincide con las configuraciones que están en el juego. Inténtalo de nuevo o restaura las configuraciones anteriores.",
  },
  "As configurações do jogo mudaram depois da interrupção e não puderam ser confirmadas com segurança.": {
    en: "The game settings changed after the interruption and could not be confirmed safely.",
    es: "Las configuraciones del juego cambiaron después de la interrupción y no pudieron confirmarse con seguridad.",
  },
  "A nuvem não está no estado esperado para esta recuperação. Reaplique o perfil desejado ou coloque em quarentena.": {
    en: "The cloud is not in the expected state for this recovery. Reapply the desired profile or store the data in quarantine.",
    es: "La nube no está en el estado esperado para esta recuperación. Vuelve a aplicar el perfil deseado o guarda los datos en cuarentena.",
  },
  "Manter configurações atuais?": {
    en: "Keep current settings?",
    es: "¿Mantener configuraciones actuales?",
  },
  Suas: { en: "Your", es: "Tus" },
  "configurações atuais": { en: "current settings", es: "configuraciones actuales" },
  "serão mantidas. Os": { en: "will be kept. The", es: "se mantendrán. Los" },
  "dados da recuperação": { en: "recovery data", es: "datos de recuperación" },
  "ficarão guardados.": { en: "will be kept.", es: "se conservarán." },
  Manter: { en: "Keep", es: "Mantener" },

  // Modal Sobre aprovado (18/12/2026)
  "Ponkan é": { en: "Ponkan is", es: "Ponkan es" },
  "gratuito e de código aberto": {
    en: "free and open source",
    es: "gratuito y de código abierto",
  },
  ". Salve, aplique e compartilhe perfis de configuração do VALORANT e consulte as ofertas da sua loja.": {
    en: ". Save, apply and share VALORANT configuration profiles and browse the offers in your store.",
    es: ". Guarda, aplica y comparte perfiles de configuración de VALORANT y consulta las ofertas de tu tienda.",
  },
  "Este é um": { en: "This is an", es: "Este es un" },
  "projeto independente": {
    en: "independent project",
    es: "proyecto independiente",
  },
  "sem endosso da Riot Games": {
    en: "not endorsed by Riot Games",
    es: "sin el respaldo de Riot Games",
  },
  "Não representa as opiniões da empresa nem das pessoas oficialmente envolvidas na produção ou administração de suas propriedades.": {
    en: "It does not represent the opinions of the company or of the people officially involved in producing or administering its properties.",
    es: "No representa las opiniones de la empresa ni de las personas oficialmente involucradas en la producción o administración de sus propiedades.",
  },
  " e demais propriedades associadas são marcas comerciais ou registradas da Riot Games, Inc.": {
    en: " and other associated properties are trademarks or registered trademarks of Riot Games, Inc.",
    es: " y otras propiedades asociadas son marcas comerciales o registradas de Riot Games, Inc.",
  },
  "Abrir repositório no GitHub": {
    en: "Open repository on GitHub",
    es: "Abrir repositorio en GitHub",
  },
  "Não foi possível abrir o navegador": {
    en: "Could not open the browser",
    es: "No se pudo abrir el navegador",
  },
  "Ambiente de desenvolvimento: sandbox": {
    en: "Development environment: sandbox",
    es: "Entorno de desarrollo: sandbox",
  },
  "Ambiente de desenvolvimento: live": {
    en: "Development environment: live",
    es: "Entorno de desarrollo: live",
  },
  "Perfil de outra conta: as configurações são transferidas sem substituir os arquivos de outras contas.": {
    en: "Profile from another account: settings are transferred without replacing other accounts' files.",
    es: "Perfil de otra cuenta: la configuración se transfiere sin reemplazar los archivos de otras cuentas.",
  },
  "Perfil nativo legado sem conta de origem registrada; a restauração é escopada à conta atual.": {
    en: "Legacy native profile without a recorded source account; restore is scoped to the current account.",
    es: "Perfil nativo heredado sin cuenta de origen registrada; la restauración se limita a la cuenta actual.",
  },
  "Perfil nativo legado sem conta de origem registrada; as configurações são transferidas de forma mesclada, sem substituir os arquivos de outras contas.": {
    en: "Legacy native profile without a recorded source account; settings are transferred as a merge, without replacing other accounts' files.",
    es: "Perfil nativo heredado sin cuenta de origen registrada; la configuración se transfiere de forma combinada, sin reemplazar los archivos de otras cuentas.",
  },
  "Não foi possível confirmar a conta atual. Abra o VALORANT nesta conta para uma restauração integral.": {
    en: "The current account could not be confirmed. Open VALORANT on this account for a full restore.",
    es: "No se pudo confirmar la cuenta actual. Abre VALORANT en esta cuenta para una restauración completa.",
  },
  "Perfil recebido por código: resolução, modo de tela e monitor não são transferidos.": {
    en: "Profile received by code: resolution, display mode and monitor are not transferred.",
    es: "Perfil recibido por código: la resolución, el modo de pantalla y el monitor no se transfieren.",
  },
  "Não foi possível ler este perfil.": {
    en: "This profile could not be read.",
    es: "No se pudo leer este perfil.",
  },
  "Verificação indisponível. Abra o VALORANT nesta conta para comparar.": {
    en: "Check unavailable. Open VALORANT on this account to compare.",
    es: "Verificación no disponible. Abre VALORANT en esta cuenta para comparar.",
  },
  "As configurações atuais diferem deste perfil.": {
    en: "Current settings differ from this profile.",
    es: "La configuración actual difiere de este perfil.",
  },
};
export function readLanguage(): Language {
  const value = localStorage.getItem("ponkan-language");
  return value === "en-US" || value === "es-ES" ? value : "pt-BR";
}
export function translate(language: Language, key: string): string {
  return language === "pt-BR"
    ? key
    : (dictionary[key]?.[language === "en-US" ? "en" : "es"] ?? key);
}
export function translateError(language: Language, error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  if (language === "pt-BR") return message;
  const keys = Object.keys(dictionary);
  const exact = dictionary[message];
  if (exact) return translate(language, message);
  const rollback = ". Recuperação da nuvem falhou: ";
  if (message.includes(rollback)) {
    const [first, ...rest] = message.split(rollback);
    return `${translateError(language, first)}. ${translate(language, "Recuperação da nuvem falhou")}: ${translateError(language, rest.join(rollback))}`;
  }
  const prefix = keys
    .sort((a, b) => b.length - a.length)
    .find((key) => message.startsWith(key + ":") || message.startsWith(key + " ("));
  return prefix ? translate(language, prefix) + message.slice(prefix.length) : message;
}

/** Friendly notifications; keep technical HTTP status separate from user-facing text. */
export function notificationError(language: Language, error: unknown): string {
  const raw = error instanceof Error ? error.message : String(error);
  const rollback = ". Recuperação da nuvem falhou: ";
  if (raw.includes(rollback)) {
    const [first, ...rest] = raw.split(rollback);
    return (
      notificationError(language, first) +
      ". " +
      translate(language, "Recuperação da nuvem falhou") +
      ": " +
      notificationError(language, rest.join(rollback))
    );
  }
  const http = raw.match(/ \(HTTP (\d{3})\)$/);
  if (http) {
    console.warn("[ponkan] Riot HTTP", Number(http[1]));
    const text = raw.slice(0, http.index);
    if (dictionary[text]) return translate(language, text);
  }
  if (raw === "Feche o VALORANT antes de continuar")
    return translate(language, "Feche o VALORANT para carregar o perfil.");
  if (raw.startsWith("Falha ao acessar arquivos:"))
    return translate(
      language,
      "Não foi possível acessar os arquivos. Verifique as permissões e tente novamente.",
    );
  if (raw === "Riot Client indisponível")
    return translate(
      language,
      "Não foi possível conectar ao Riot Client. Abra o cliente e verifique sua conexão.",
    );
  if (
    raw === "Sessão Riot inválida" ||
    raw === "Token de acesso não disponível" ||
    raw === "Token Riot não disponível"
  )
    return translate(
      language,
      "Não foi possível obter a sessão da Riot. Verifique se você está conectado.",
    );
  // Retain existing specific validation messages, including portable profile details.
  if (raw === "[object Object]" || raw === "undefined" || raw === "null" || !raw.trim())
    return translate(language, "Não foi possível concluir a operação. Tente novamente.");
  return translateError(language, raw);
}
