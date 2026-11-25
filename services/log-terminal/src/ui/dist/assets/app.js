(function(){const e=document.createElement("link").relList;if(e&&e.supports&&e.supports("modulepreload"))return;for(const i of document.querySelectorAll('link[rel="modulepreload"]'))s(i);new MutationObserver(i=>{for(const a of i)if(a.type==="childList")for(const o of a.addedNodes)o.tagName==="LINK"&&o.rel==="modulepreload"&&s(o)}).observe(document,{childList:!0,subtree:!0});function t(i){const a={};return i.integrity&&(a.integrity=i.integrity),i.referrerPolicy&&(a.referrerPolicy=i.referrerPolicy),i.crossOrigin==="use-credentials"?a.credentials="include":i.crossOrigin==="anonymous"?a.credentials="omit":a.credentials="same-origin",a}function s(i){if(i.ep)return;i.ep=!0;const a=t(i);fetch(i.href,a)}})();const we={"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"},Ae={...we,"`":"&#96;"},oe=["B","KB","MB","GB","TB"];function h(r,e=document){return e.querySelector(r)}function O(r,e=document){return Array.from(e.querySelectorAll(r))}function n(r){return r.replace(/[&<>"']/g,e=>we[e]??e)}function b(r){return r.replace(/[&<>"'`]/g,e=>Ae[e]??e)}function K(r){const e=r.trim();if(e.length===0)return"--:--:--";const t=new Date(e);if(!Number.isNaN(t.getTime())){const i=String(t.getHours()).padStart(2,"0"),a=String(t.getMinutes()).padStart(2,"0"),o=String(t.getSeconds()).padStart(2,"0"),l=String(t.getMilliseconds()).padStart(3,"0");return`${i}:${a}:${o}.${l}`}return/(\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?)/.exec(e)?.[1]??e}function Ce(r){if(!Number.isFinite(r)||r<=0)return"0 B";let e=r,t=0;for(;e>=1024&&t<oe.length-1;)e/=1024,t+=1;const s=oe[t]??"B";return t===0?`${Math.round(e)} ${s}`:`${e>=100?e.toFixed(0):e.toFixed(1)} ${s}`}class k{root;#e=new AbortController;#t=[];#s=!1;constructor(e){this.root=e}get isMounted(){return this.#s}get signal(){return this.#e.signal}on(e,t,s,i){const a=i===void 0?{signal:this.#e.signal}:{...i,signal:this.#e.signal};return e.addEventListener(t,s,a),this}own(e){return this.#t.push(e),e}mount(){return this.#s?this:(this.#e.signal.aborted&&(this.#e=new AbortController),this.#s=!0,this.onMount(),this)}onDestroy(){}destroy(){if(!(!this.#s&&this.#t.length===0)){this.#s&&(this.onDestroy(),this.#s=!1),this.#e.abort();for(let e=this.#t.length-1;e>=0;e-=1){const t=this.#t[e];t!==void 0&&t()}this.#t=[]}}}const le="__facepay_storage_probe__";class V{#e=new Map;#t;constructor(e){if(e!==void 0){this.#t=e;return}this.#t=V.#s()}read(e){if(this.#t!==null)try{return this.#t.getItem(e)}catch{return this.#e.get(e)??null}return this.#e.get(e)??null}write(e,t){if(this.#t!==null)try{this.#t.setItem(e,t);return}catch{this.#e.set(e,t);return}this.#e.set(e,t)}remove(e){if(this.#t!==null)try{this.#t.removeItem(e)}catch{this.#e.delete(e)}this.#e.delete(e)}static#s(){try{if(typeof window>"u"||!("localStorage"in window))return null;const e=window.localStorage;return e.setItem(le,"1"),e.removeItem(le),e}catch{return null}}}const Ie="en";function ye(r){return r==="en"||r==="ru"||r==="es-UY"}const Z={"nav.brandSubtitle":"Biometric POS Log Terminal","nav.sectionWorkspace":"Workspace","nav.sectionActions":"Simulation","nav.overview":"Overview","nav.pipeline":"Live Pipeline","nav.terminal":"Log Terminal","nav.traces":"Traces","nav.settings":"Settings & Files","nav.quickSimulate":"Quick Simulate","topbar.runtimeOn":"Capture ON","topbar.runtimeOff":"Capture OFF","topbar.statusLive":"Live SSE","topbar.statusPolling":"Polling","topbar.statusPaused":"Paused","topbar.statusOffline":"Offline","topbar.themeDark":"Dark theme","topbar.themeLight":"Light theme","topbar.themeToggle":"Toggle theme","topbar.languageLabel":"Language","topbar.refresh":"Refresh","topbar.errors":"Errors","topbar.warnings":"Warnings","topbar.traces":"Traces","topbar.entries":"Entries","overview.title":"System Overview","overview.subtitle":"Real-time observability across FacePay POS services, biometric workers, and payment flows.","overview.kpiTotalEntries":"Log Entries","overview.kpiActiveTraces":"Correlated Traces","overview.kpiErrors":"Errors","overview.kpiWarnings":"Warnings","overview.kpiFiles":"Discovered Files","overview.kpiLogLevel":"Active Log Level","overview.servicesTitle":"Services Health","overview.servicesEmpty":"No service activity ingested yet. Start the stand or run a simulation.","overview.categoriesTitle":"Log Sources by Category","overview.recentTracesTitle":"Recent End-to-End Flows","overview.recentTracesEmpty":"No correlated traces yet. Simulate an operation to inspect a full flow.","overview.openInTerminal":"Open in terminal","overview.inspectTrace":"Inspect trace","overview.quickActionsTitle":"Simulate a Payment Flow","overview.simulateDesc":"Generate realistic redacted end-to-end telemetry across all 8 pipeline stages.","overview.filesCount":"{count} files","overview.entriesCount":"{count} entries","overview.viewAllTraces":"All traces","overview.viewPipeline":"Open pipeline","pipeline.title":"Biometric Pipeline","pipeline.subtitle":"Watch the live biometric payment flow from Android POS capture to hash-chained audit.","pipeline.animateFlow":"Animate flow","pipeline.animating":"Animating...","pipeline.stopAnimation":"Stop animation","pipeline.selectTrace":"Select trace","pipeline.noTraces":"No traces available","pipeline.liveFlow":"Live architecture topology","pipeline.stepLabel":"Step {step}","pipeline.requests":"Events","pipeline.errors":"Errors","pipeline.warnings":"Warnings","pipeline.latency":"Latency","pipeline.filterLogs":"Filter terminal logs","pipeline.clearSelection":"Clear selection","pipeline.legendIdle":"Idle","pipeline.legendOk":"Healthy","pipeline.legendWarn":"Warning","pipeline.legendError":"Error","pipeline.selectedNodeTitle":"Selected Stage","pipeline.protocolLabel":"Protocol","pipeline.hopsTitle":"Trace Hops","pipeline.noHops":"Select or simulate a trace to inspect stage-by-stage latency.","terminal.title":"Log Terminal","terminal.subtitle":"Multi-tab live log stream with regex search, split panes, bookmarks, and export.","terminal.newTab":"New tab","terminal.closeTab":"Close tab","terminal.defaultTabTitle":"Stream #{num}","terminal.splitView":"Split screen","terminal.singleView":"Single pane","terminal.searchPlaceholder":"Filter by text, service, or /regex/...","terminal.requestIdPlaceholder":"request_id...","terminal.allCategories":"All categories","terminal.allServices":"All services","terminal.allLevels":"All levels","terminal.pause":"Pause","terminal.resume":"Resume","terminal.autoScroll":"Auto-scroll","terminal.bookmarksOnly":"Bookmarks","terminal.clearFilters":"Reset filters","terminal.export":"Export","terminal.exportJsonl":"Export JSONL","terminal.exportJson":"Export JSON","terminal.exportCsv":"Export CSV","terminal.exportLog":"Export plain .log","terminal.bufferedNotice":"{count} new entries buffered while paused","terminal.showingCount":"Showing {shown} of {total}","terminal.emptyTitle":"No matching log entries","terminal.emptyHint":"Adjust active filters, switch category, or trigger a simulated flow.","terminal.simulatedBadge":"SIM","terminal.bookmarkAdd":"Bookmark entry","terminal.bookmarkRemove":"Remove bookmark","terminal.colTime":"Time","terminal.colLevel":"Level","terminal.colService":"Service","terminal.colMessage":"Message","terminal.colTrace":"Trace","terminal.clearSimulated":"Clear simulated","terminal.fileFilterActive":"File: {file}","traces.title":"Correlated Traces","traces.subtitle":"Inspect multi-service request timelines correlated by request_id across NATS and REST.","traces.listTitle":"Captured Flows","traces.detailTitle":"Trace Timeline","traces.emptyList":"No traces recorded yet. Run a flow or trigger a simulator scenario.","traces.selectHint":"Select a trace from the list to inspect its hops and correlated log entries.","traces.duration":"Total duration","traces.hopsCount":"{count} hops","traces.status":"Status","traces.outcome":"Outcome","traces.currentNode":"Last stage","traces.timelineTitle":"Stage Breakdown","traces.relatedLogsTitle":"Correlated Logs","traces.openLogs":"Open in terminal","traces.replayInPipeline":"Replay in pipeline","traces.startedAt":"Started","traces.updatedAt":"Updated","traces.flowKind":"Flow","traces.noRelatedLogs":"No log entries found for this trace.","settings.title":"Settings & Files","settings.subtitle":"Control runtime log capture, verbosity levels, discovered files, and registered parsers.","settings.captureTitle":"Runtime Capture","settings.captureDesc":"Enable or pause real-time file tailing and SSE broadcasting.","settings.captureEnabled":"Capture active","settings.captureDisabled":"Capture paused","settings.logLevelTitle":"Log Verbosity Control","settings.logLevelDesc":"Writes out/logs/.log-level for local services and/or Docker containers.","settings.scopeBoth":"Local + Docker","settings.scopeLocal":"Local only","settings.scopeDocker":"Docker only","settings.localLevel":"Local level","settings.dockerLevel":"Docker level","settings.sourceLabel":"Source: {source}","settings.applyLevel":"Apply level","settings.filesTitle":"Discovered Files","settings.filesDesc":"Files currently tailed under the configured out/ directory.","settings.filesEmpty":"No log or report files discovered under out/ yet.","settings.filePath":"Path","settings.fileCategory":"Category","settings.fileService":"Service","settings.fileSize":"Size","settings.fileLines":"Lines","settings.fileAction":"Action","settings.openFile":"Open","settings.parsersTitle":"Registered Parsers","settings.parsersDesc":"Active log line parsers decoding structured and transcript streams.","settings.outDirLabel":"Output directory","settings.simulatorTitle":"Flow Simulator","settings.simulatorDesc":"Inject synthetic FacePay payment scenarios without modifying real log files.","settings.clearSimulated":"Clear simulated entries","drawer.title":"Log Entry Inspector","drawer.close":"Close","drawer.copyJson":"Copy JSON","drawer.copied":"Copied","drawer.filterByTrace":"Filter trace","drawer.filterByService":"Filter service","drawer.filterByFile":"Filter file","drawer.bookmark":"Bookmark","drawer.bookmarked":"Bookmarked","drawer.metadata":"Metadata","drawer.fields":"Structured Fields","drawer.noFields":"No extra structured fields.","drawer.rawJson":"Normalized JSON","drawer.fieldTimestamp":"Timestamp","drawer.fieldLevel":"Severity","drawer.fieldCategory":"Category","drawer.fieldService":"Service","drawer.fieldNode":"Pipeline Node","drawer.fieldTarget":"Target","drawer.fieldRequestId":"Request ID","drawer.fieldSpan":"Span","drawer.fieldDuration":"Duration","drawer.fieldDecision":"Decision","drawer.fieldOutcome":"Outcome","drawer.fieldFile":"File & Line","drawer.fieldFormat":"Parser Format","toast.simulationStarted":"Simulated {scenario} ({count} entries, {requestId})","toast.simulationCleared":"Cleared all simulated entries","toast.simulationError":"Simulation failed: {message}","toast.logLevelUpdated":"Log level updated (local: {local}, docker: {docker})","toast.logLevelError":"Failed to update log level: {message}","toast.runtimeToggledOn":"Log capture resumed","toast.runtimeToggledOff":"Log capture paused","toast.runtimeToggleError":"Failed to toggle capture: {message}","toast.copiedJson":"Log JSON copied to clipboard","toast.copyFailed":"Could not copy to clipboard","toast.streamReconnected":"Live SSE stream connected","toast.streamFallbackPolling":"SSE disconnected — using background polling","toast.apiError":"API error: {message}","node.androidPos.title":"Android POS","node.androidPos.subtitle":"CameraX, BestShot & Smile Liveness","node.gateway.title":"HTTPS Gateway","node.gateway.subtitle":"mTLS, Anti-Replay & Rate Limit","node.nats.title":"NATS JetStream","node.nats.subtitle":"Protobuf RPC & Event Bus","node.biometricWorker.title":"Biometric Worker","node.biometricWorker.subtitle":"MiniFASNet Liveness & SFace 128-D","node.identityService.title":"Identity Service","node.identityService.subtitle":"Enrollment & 1:N Thresholds","node.storage.title":"Qdrant & Postgres","node.storage.subtitle":"Face Vectors & Relational Store","node.paymentAdapter.title":"Payment Adapter","node.paymentAdapter.subtitle":"Sale, Void & Bank Simulator","node.auditService.title":"Audit Service","node.auditService.subtitle":"SHA-256 Hash-Chained Trail","category.all":"All","category.services":"Services","category.docker":"Docker","category.android":"Android","category.xtask":"xtask","category.stand":"Stand","category.tests":"Tests","category.reports":"Reports","scenario.happyPayment":"Happy Payment","scenario.spoofBlocked":"Spoof Blocked","scenario.enrollment":"Enrollment","scenario.bankDecline":"Bank Decline","scenario.clear":"Clear Simulated","level.off":"Off","level.offDesc":"Silence file logs completely (errors stay minimal).","level.important":"Important","level.importantDesc":"Balanced INFO/WARN/ERROR operational telemetry.","level.all":"All (Debug/Trace)","level.allDesc":"Full diagnostic trace across every service and span."},xe={"nav.brandSubtitle":"Terminal de logs POS biométrico","nav.sectionWorkspace":"Espacio de trabajo","nav.sectionActions":"Simulación","nav.overview":"Resumen","nav.pipeline":"Flujo en vivo","nav.terminal":"Terminal de logs","nav.traces":"Trazas","nav.settings":"Ajustes y archivos","nav.quickSimulate":"Simulación rápida","topbar.runtimeOn":"Captura ACTIVA","topbar.runtimeOff":"Captura APAGADA","topbar.statusLive":"SSE en vivo","topbar.statusPolling":"Sondeo","topbar.statusPaused":"Pausado","topbar.statusOffline":"Sin conexión","topbar.themeDark":"Tema oscuro","topbar.themeLight":"Tema claro","topbar.themeToggle":"Cambiá el tema","topbar.languageLabel":"Idioma","topbar.refresh":"Actualizá","topbar.errors":"Errores","topbar.warnings":"Avisos","topbar.traces":"Trazas","topbar.entries":"Entradas","overview.title":"Resumen del sistema","overview.subtitle":"Mirá la observabilidad en vivo de los servicios FacePay POS, biometría y pagos.","overview.kpiTotalEntries":"Entradas de log","overview.kpiActiveTraces":"Trazas correlacionadas","overview.kpiErrors":"Errores","overview.kpiWarnings":"Advertencias","overview.kpiFiles":"Archivos detectados","overview.kpiLogLevel":"Nivel de log activo","overview.servicesTitle":"Estado de los servicios","overview.servicesEmpty":"Todavía no llegó actividad de servicios. Levantá el entorno o simulá una operación.","overview.categoriesTitle":"Fuentes por categoría","overview.recentTracesTitle":"Flujos recientes punta a punta","overview.recentTracesEmpty":"Todavía no hay trazas correlacionadas. Simulá una operación para ver el recorrido completo.","overview.openInTerminal":"Abrí en la terminal","overview.inspectTrace":"Mirá la traza","overview.quickActionsTitle":"Simulá una operación","overview.simulateDesc":"Generá telemetría realista y anonimizada a lo largo de las 8 etapas del pipeline.","overview.filesCount":"{count} archivos","overview.entriesCount":"{count} entradas","overview.viewAllTraces":"Todas las trazas","overview.viewPipeline":"Abrí el flujo","pipeline.title":"Flujo biométrico","pipeline.subtitle":"Mirá el flujo biométrico en vivo desde la captura en Android POS hasta la auditoría encadenada.","pipeline.animateFlow":"Animá el recorrido","pipeline.animating":"Animando...","pipeline.stopAnimation":"Detené la animación","pipeline.selectTrace":"Elegí una traza","pipeline.noTraces":"No hay trazas disponibles","pipeline.liveFlow":"Topología de arquitectura en vivo","pipeline.stepLabel":"Paso {step}","pipeline.requests":"Eventos","pipeline.errors":"Errores","pipeline.warnings":"Avisos","pipeline.latency":"Latencia","pipeline.filterLogs":"Filtrá logs de esta etapa","pipeline.clearSelection":"Limpiá la selección","pipeline.legendIdle":"Inactivo","pipeline.legendOk":"Saludable","pipeline.legendWarn":"Advertencia","pipeline.legendError":"Error","pipeline.selectedNodeTitle":"Etapa seleccionada","pipeline.protocolLabel":"Protocolo","pipeline.hopsTitle":"Saltos de la traza","pipeline.noHops":"Elegí o simulá una traza para revisar la latencia paso a paso.","terminal.title":"Terminal de logs","terminal.subtitle":"Seguí el stream en vivo con pestañas múltiples, regex, pantalla dividida, marcadores y exportación.","terminal.newTab":"Abrí una pestaña nueva","terminal.closeTab":"Cerrá la pestaña","terminal.defaultTabTitle":"Flujo #{num}","terminal.splitView":"Dividí la pantalla","terminal.singleView":"Panel único","terminal.searchPlaceholder":"Filtrá por texto, servicio o /regex/...","terminal.requestIdPlaceholder":"Filtrá por request_id...","terminal.allCategories":"Todas las categorías","terminal.allServices":"Todos los servicios","terminal.allLevels":"Todos los niveles","terminal.pause":"Pausá","terminal.resume":"Reanudá","terminal.autoScroll":"Auto-scroll","terminal.bookmarksOnly":"Marcadores","terminal.clearFilters":"Limpiá los filtros","terminal.export":"Exportá","terminal.exportJsonl":"Exportá JSONL","terminal.exportJson":"Exportá JSON","terminal.exportCsv":"Exportá CSV","terminal.exportLog":"Exportá .log plano","terminal.bufferedNotice":"{count} entradas nuevas en cola mientras estás en pausa","terminal.showingCount":"Mostrando {shown} de {total}","terminal.emptyTitle":"No hay entradas que coincidan","terminal.emptyHint":"Ajustá los filtros activos, cambiá de categoría o simulá una operación.","terminal.simulatedBadge":"SIM","terminal.bookmarkAdd":"Guardá marcador","terminal.bookmarkRemove":"Quitá marcador","terminal.colTime":"Hora","terminal.colLevel":"Nivel","terminal.colService":"Servicio","terminal.colMessage":"Mensaje","terminal.colTrace":"Traza","terminal.clearSimulated":"Limpiá los simulados","terminal.fileFilterActive":"Archivo: {file}","traces.title":"Trazas correlacionadas","traces.subtitle":"Revisá líneas de tiempo multiservicio correlacionadas por request_id entre REST y NATS.","traces.listTitle":"Flujos capturados","traces.detailTitle":"Línea de tiempo","traces.emptyList":"Todavía no se registraron trazas. Corré un flujo o simulá una operación.","traces.selectHint":"Elegí una traza de la lista para ver sus saltos y logs relacionados.","traces.duration":"Duración total","traces.hopsCount":"{count} saltos","traces.status":"Estado","traces.outcome":"Resultado","traces.currentNode":"Última etapa","traces.timelineTitle":"Detalle por etapa","traces.relatedLogsTitle":"Logs relacionados","traces.openLogs":"Abrí en la terminal","traces.replayInPipeline":"Reproducí en el flujo","traces.startedAt":"Inicio","traces.updatedAt":"Actualizado","traces.flowKind":"Tipo de flujo","traces.noRelatedLogs":"No se encontraron logs para esta traza.","settings.title":"Ajustes y archivos","settings.subtitle":"Controlá la captura en tiempo real, el nivel de detalle, los archivos detectados y los parsers.","settings.captureTitle":"Captura en tiempo real","settings.captureDesc":"Activá o pausá el seguimiento de archivos y la transmisión SSE.","settings.captureEnabled":"Captura activa","settings.captureDisabled":"Captura pausada","settings.logLevelTitle":"Nivel de logs","settings.logLevelDesc":"Escribe out/logs/.log-level para servicios locales y/o contenedores Docker.","settings.scopeBoth":"Local + Docker","settings.scopeLocal":"Solo local","settings.scopeDocker":"Solo Docker","settings.localLevel":"Nivel local","settings.dockerLevel":"Nivel Docker","settings.sourceLabel":"Origen: {source}","settings.applyLevel":"Aplicá el nivel","settings.filesTitle":"Archivos detectados","settings.filesDesc":"Archivos monitoreados actualmente dentro del directorio out/.","settings.filesEmpty":"Todavía no se detectaron archivos de log ni reportes en out/.","settings.filePath":"Ruta","settings.fileCategory":"Categoría","settings.fileService":"Servicio","settings.fileSize":"Tamaño","settings.fileLines":"Líneas","settings.fileAction":"Acción","settings.openFile":"Abrí","settings.parsersTitle":"Parsers registrados","settings.parsersDesc":"Parsers activos que interpretan streams JSONL y salidas de texto.","settings.outDirLabel":"Directorio de salida","settings.simulatorTitle":"Simulador de flujos","settings.simulatorDesc":"Inyectá escenarios sintéticos de FacePay sin tocar los archivos reales.","settings.clearSimulated":"Limpiá los simulados","drawer.title":"Inspector de entrada","drawer.close":"Cerrá","drawer.copyJson":"Copiá el JSON","drawer.copied":"Copiado","drawer.filterByTrace":"Filtrá por traza","drawer.filterByService":"Filtrá por servicio","drawer.filterByFile":"Filtrá por archivo","drawer.bookmark":"Marcador","drawer.bookmarked":"Marcado","drawer.metadata":"Metadatos","drawer.fields":"Campos estructurados","drawer.noFields":"Sin campos estructurados adicionales.","drawer.rawJson":"JSON normalizado","drawer.fieldTimestamp":"Marca temporal","drawer.fieldLevel":"Severidad","drawer.fieldCategory":"Categoría","drawer.fieldService":"Servicio","drawer.fieldNode":"Nodo del flujo","drawer.fieldTarget":"Módulo","drawer.fieldRequestId":"Request ID","drawer.fieldSpan":"Span","drawer.fieldDuration":"Duración","drawer.fieldDecision":"Decisión","drawer.fieldOutcome":"Resultado","drawer.fieldFile":"Archivo y línea","drawer.fieldFormat":"Formato de parser","toast.simulationStarted":"Simulaste {scenario} ({count} entradas, {requestId})","toast.simulationCleared":"Limpiaste todas las entradas simuladas","toast.simulationError":"Falló la simulación: {message}","toast.logLevelUpdated":"Nivel actualizado (local: {local}, docker: {docker})","toast.logLevelError":"No se pudo actualizar el nivel: {message}","toast.runtimeToggledOn":"Reanudaste la captura de logs","toast.runtimeToggledOff":"Pausaste la captura de logs","toast.runtimeToggleError":"No se pudo cambiar la captura: {message}","toast.copiedJson":"Copiaste el JSON al portapapeles","toast.copyFailed":"No se pudo copiar al portapapeles","toast.streamReconnected":"Stream SSE conectado en vivo","toast.streamFallbackPolling":"SSE desconectado — usando sondeo en segundo plano","toast.apiError":"Error de API: {message}","node.androidPos.title":"Android POS","node.androidPos.subtitle":"CameraX, BestShot y prueba de sonrisa","node.gateway.title":"Gateway HTTPS","node.gateway.subtitle":"mTLS, anti-replay y límite de tasa","node.nats.title":"NATS JetStream","node.nats.subtitle":"RPC Protobuf y bus de eventos","node.biometricWorker.title":"Worker Biométrico","node.biometricWorker.subtitle":"Liveness MiniFASNet y SFace 128-D","node.identityService.title":"Servicio de Identidad","node.identityService.subtitle":"Enrolamiento y umbrales 1:N","node.storage.title":"Qdrant y Postgres","node.storage.subtitle":"Vectores faciales y base relacional","node.paymentAdapter.title":"Adaptador de Pagos","node.paymentAdapter.subtitle":"Venta, anulación y simulador bancario","node.auditService.title":"Servicio de Auditoría","node.auditService.subtitle":"Registro encadenado con SHA-256","category.all":"Todo","category.services":"Servicios","category.docker":"Docker","category.android":"Android","category.xtask":"xtask","category.stand":"Stand","category.tests":"Tests","category.reports":"Reportes","scenario.happyPayment":"Pago exitoso","scenario.spoofBlocked":"Spoof bloqueado","scenario.enrollment":"Enrolamiento","scenario.bankDecline":"Rechazo bancario","scenario.clear":"Limpiá los simulados","level.off":"Apagado","level.offDesc":"Silenciá los logs de archivo al mínimo.","level.important":"Importante","level.importantDesc":"Telemetría operativa balanceada INFO/WARN/ERROR.","level.all":"Todo (Debug/Trace)","level.allDesc":"Trazabilidad diagnóstica completa en cada servicio y span."},Me={"nav.brandSubtitle":"Терминал логов биометрического POS","nav.sectionWorkspace":"Рабочая область","nav.sectionActions":"Симуляция","nav.overview":"Обзор","nav.pipeline":"Поток процесса","nav.terminal":"Терминал логов","nav.traces":"Трейсы","nav.settings":"Настройки и файлы","nav.quickSimulate":"Быстрая симуляция","topbar.runtimeOn":"Сбор ВКЛ","topbar.runtimeOff":"Сбор ВЫКЛ","topbar.statusLive":"Live SSE","topbar.statusPolling":"Опрос","topbar.statusPaused":"Пауза","topbar.statusOffline":"Офлайн","topbar.themeDark":"Тёмная тема","topbar.themeLight":"Светлая тема","topbar.themeToggle":"Переключить тему","topbar.languageLabel":"Язык","topbar.refresh":"Обновить","topbar.errors":"Ошибки","topbar.warnings":"Предупр.","topbar.traces":"Трейсы","topbar.entries":"Записи","overview.title":"Обзор системы","overview.subtitle":"Наблюдаемость в реальном времени по сервисам FacePay POS, биометрии и платёжным сценариям.","overview.kpiTotalEntries":"Записей логов","overview.kpiActiveTraces":"Коррелированных трейсов","overview.kpiErrors":"Ошибок","overview.kpiWarnings":"Предупреждений","overview.kpiFiles":"Найденных файлов","overview.kpiLogLevel":"Уровень логирования","overview.servicesTitle":"Состояние сервисов","overview.servicesEmpty":"События сервисов ещё не поступали. Запустите стенд или симуляцию.","overview.categoriesTitle":"Источники по категориям","overview.recentTracesTitle":"Последние сквозные операции","overview.recentTracesEmpty":"Коррелированных трейсов пока нет. Запустите симуляцию, чтобы увидеть прохождение запроса.","overview.openInTerminal":"Открыть в терминале","overview.inspectTrace":"Разобрать трейс","overview.quickActionsTitle":"Симуляция платёжного потока","overview.simulateDesc":"Генерация реалистичной обезличенной телеметрии по всем 8 этапам конвейера.","overview.filesCount":"{count} файлов","overview.entriesCount":"{count} записей","overview.viewAllTraces":"Все трейсы","overview.viewPipeline":"Открыть поток","pipeline.title":"Биометрический конвейер","pipeline.subtitle":"Наблюдайте живой поток биометрической оплаты от Android POS до хеш-цепочки аудита.","pipeline.animateFlow":"Анимировать путь","pipeline.animating":"Анимация...","pipeline.stopAnimation":"Остановить","pipeline.selectTrace":"Выбрать трейс","pipeline.noTraces":"Нет доступных трейсов","pipeline.liveFlow":"Живая топология архитектуры","pipeline.stepLabel":"Этап {step}","pipeline.requests":"События","pipeline.errors":"Ошибки","pipeline.warnings":"Предупр.","pipeline.latency":"Задержка","pipeline.filterLogs":"Открыть логи этапа","pipeline.clearSelection":"Сбросить выбор","pipeline.legendIdle":"Ожидание","pipeline.legendOk":"Норма","pipeline.legendWarn":"Предупреждение","pipeline.legendError":"Ошибка","pipeline.selectedNodeTitle":"Выбранный узел","pipeline.protocolLabel":"Протокол","pipeline.hopsTitle":"Шаги трейса","pipeline.noHops":"Выберите или симулируйте трейс, чтобы увидеть задержки по этапам.","terminal.title":"Терминал логов","terminal.subtitle":"Многовкладочный живой поток логов с поиском по regex, разделением экрана, закладками и экспортом.","terminal.newTab":"Новая вкладка","terminal.closeTab":"Закрыть вкладку","terminal.defaultTabTitle":"Поток #{num}","terminal.splitView":"Разделить экран","terminal.singleView":"Одна панель","terminal.searchPlaceholder":"Фильтр по тексту, сервису или /regex/...","terminal.requestIdPlaceholder":"request_id...","terminal.allCategories":"Все категории","terminal.allServices":"Все сервисы","terminal.allLevels":"Все уровни","terminal.pause":"Пауза","terminal.resume":"Продолжить","terminal.autoScroll":"Автопрокрутка","terminal.bookmarksOnly":"Закладки","terminal.clearFilters":"Сбросить фильтры","terminal.export":"Экспорт","terminal.exportJsonl":"Экспорт JSONL","terminal.exportJson":"Экспорт JSON","terminal.exportCsv":"Экспорт CSV","terminal.exportLog":"Экспорт .log","terminal.bufferedNotice":"Накоплено {count} новых записей на паузе","terminal.showingCount":"Показано {shown} из {total}","terminal.emptyTitle":"Подходящих записей нет","terminal.emptyHint":"Измените фильтры, выберите другую категорию или запустите симуляцию.","terminal.simulatedBadge":"СИМ","terminal.bookmarkAdd":"В закладки","terminal.bookmarkRemove":"Убрать закладку","terminal.colTime":"Время","terminal.colLevel":"Уровень","terminal.colService":"Сервис","terminal.colMessage":"Сообщение","terminal.colTrace":"Трейс","terminal.clearSimulated":"Очистить симуляцию","terminal.fileFilterActive":"Файл: {file}","traces.title":"Коррелированные трейсы","traces.subtitle":"Хронология межсервисных запросов по request_id через HTTPS mTLS и NATS JetStream.","traces.listTitle":"Зафиксированные потоки","traces.detailTitle":"Таймлайн трейса","traces.emptyList":"Трейсы ещё не зафиксированы. Выполните операцию или запустите сценарий симуляции.","traces.selectHint":"Выберите трейс в списке, чтобы увидеть его шаги и связанные логи.","traces.duration":"Общая длительность","traces.hopsCount":"{count} шагов","traces.status":"Статус","traces.outcome":"Результат","traces.currentNode":"Последний узел","traces.timelineTitle":"Детализация по этапам","traces.relatedLogsTitle":"Связанные логи","traces.openLogs":"Открыть в терминале","traces.replayInPipeline":"Воспроизвести на схеме","traces.startedAt":"Начало","traces.updatedAt":"Обновлено","traces.flowKind":"Сценарий","traces.noRelatedLogs":"Для этого трейса записи логов не найдены.","settings.title":"Настройки и файлы","settings.subtitle":"Управление сбором логов, уровнем детализации, отслеживаемыми файлами и парсерами.","settings.captureTitle":"Сбор логов в реальном времени","settings.captureDesc":"Включение и приостановка чтения файлов из out/ и трансляции SSE.","settings.captureEnabled":"Сбор активен","settings.captureDisabled":"Сбор на паузе","settings.logLevelTitle":"Уровень детализации логов","settings.logLevelDesc":"Записывает out/logs/.log-level для локальных сервисов и/или контейнеров Docker.","settings.scopeBoth":"Локально + Docker","settings.scopeLocal":"Только локально","settings.scopeDocker":"Только Docker","settings.localLevel":"Локальный уровень","settings.dockerLevel":"Уровень Docker","settings.sourceLabel":"Источник: {source}","settings.applyLevel":"Применить уровень","settings.filesTitle":"Обнаруженные файлы","settings.filesDesc":"Файлы, отслеживаемые сейчас в каталоге out/.","settings.filesEmpty":"Файлы логов и отчётов в каталоге out/ пока не обнаружены.","settings.filePath":"Путь","settings.fileCategory":"Категория","settings.fileService":"Сервис","settings.fileSize":"Размер","settings.fileLines":"Строк","settings.fileAction":"Действие","settings.openFile":"Открыть","settings.parsersTitle":"Зарегистрированные парсеры","settings.parsersDesc":"Активные парсеры структурированных JSONL и текстовых протоколов.","settings.outDirLabel":"Каталог вывода","settings.simulatorTitle":"Симулятор потоков","settings.simulatorDesc":"Генерация тестовых сценариев FacePay без изменения реальных файлов логов.","settings.clearSimulated":"Очистить симулированные","drawer.title":"Инспектор записи лога","drawer.close":"Закрыть","drawer.copyJson":"Копировать JSON","drawer.copied":"Скопировано","drawer.filterByTrace":"Фильтр по трейсу","drawer.filterByService":"Фильтр по сервису","drawer.filterByFile":"Фильтр по файлу","drawer.bookmark":"В закладки","drawer.bookmarked":"В закладках","drawer.metadata":"Метаданные","drawer.fields":"Структурированные поля","drawer.noFields":"Дополнительных структурированных полей нет.","drawer.rawJson":"Нормализованный JSON","drawer.fieldTimestamp":"Время","drawer.fieldLevel":"Уровень","drawer.fieldCategory":"Категория","drawer.fieldService":"Сервис","drawer.fieldNode":"Узел конвейера","drawer.fieldTarget":"Модуль","drawer.fieldRequestId":"Request ID","drawer.fieldSpan":"Span","drawer.fieldDuration":"Длительность","drawer.fieldDecision":"Решение","drawer.fieldOutcome":"Итог","drawer.fieldFile":"Файл и строка","drawer.fieldFormat":"Формат парсера","toast.simulationStarted":"Запущена симуляция {scenario} ({count} записей, {requestId})","toast.simulationCleared":"Все симулированные записи очищены","toast.simulationError":"Ошибка симуляции: {message}","toast.logLevelUpdated":"Уровень логов обновлён (локально: {local}, docker: {docker})","toast.logLevelError":"Не удалось обновить уровень логов: {message}","toast.runtimeToggledOn":"Сбор логов возобновлён","toast.runtimeToggledOff":"Сбор логов приостановлен","toast.runtimeToggleError":"Не удалось переключить сбор: {message}","toast.copiedJson":"JSON записи скопирован в буфер обмена","toast.copyFailed":"Не удалось скопировать в буфер обмена","toast.streamReconnected":"Подключён поток SSE","toast.streamFallbackPolling":"SSE отключён — используется фоновый опрос","toast.apiError":"Ошибка API: {message}","node.androidPos.title":"Android POS","node.androidPos.subtitle":"CameraX, BestShot и проверка улыбкой","node.gateway.title":"HTTPS Шлюз","node.gateway.subtitle":"mTLS, защита от повторов и лимиты","node.nats.title":"NATS JetStream","node.nats.subtitle":"Protobuf RPC и шина событий","node.biometricWorker.title":"Биометрический воркер","node.biometricWorker.subtitle":"MiniFASNet Liveness и SFace 128-D","node.identityService.title":"Сервис идентификации","node.identityService.subtitle":"Регистрация и поиск 1:N по порогам","node.storage.title":"Qdrant и Postgres","node.storage.subtitle":"Векторы лиц и реляционная БД","node.paymentAdapter.title":"Платёжный адаптер","node.paymentAdapter.subtitle":"Оплата, отмена и симулятор банка","node.auditService.title":"Сервис аудита","node.auditService.subtitle":"Цепочка решений с SHA-256","category.all":"Все","category.services":"Сервисы","category.docker":"Docker","category.android":"Android","category.xtask":"xtask","category.stand":"Стенд","category.tests":"Тесты","category.reports":"Отчёты","scenario.happyPayment":"Успешная оплата","scenario.spoofBlocked":"Блокировка спуфа","scenario.enrollment":"Регистрация лица","scenario.bankDecline":"Отказ банка","scenario.clear":"Очистить симуляцию","level.off":"Выкл","level.offDesc":"Отключить запись подробных файлов логов.","level.important":"Важное","level.importantDesc":"Сбалансированная телеметрия INFO/WARN/ERROR.","level.all":"Все (Debug/Trace)","level.allDesc":"Полная диагностическая трассировка всех сервисов и спанов."},ce="facepay-log-terminal-locale",de={en:Z,ru:Me,"es-UY":xe},Oe=new Set(Object.keys(Z));class D{#e;#t=new Set;#s;constructor(e=new V,t){if(this.#e=e,t!==void 0)this.#s=t;else{const s=this.#e.read(ce);this.#s=s!==null&&ye(s)?s:Ie}this.#a()}get locale(){return this.#s}static isTranslationKey(e){return Oe.has(e)}static getDictionary(e){return de[e]}setLocale(e){if(this.#s!==e){this.#s=e,this.#e.write(ce,e),this.#a();for(const t of[...this.#t])t(e)}}t(e,t){const s=de[this.#s][e]??Z[e];return t===void 0?s:s.replace(/\{(\w+)\}/g,(i,a)=>{const o=t[a];return o===void 0?i:String(o)})}subscribe(e){return this.#t.add(e),()=>{this.#t.delete(e)}}#a(){typeof document<"u"&&document.documentElement!==null&&(document.documentElement.lang=this.#s)}}class Ne extends k{#e;constructor(e,t){super(e),this.#e=t}onMount(){this.own(this.#e.subscribe(()=>{this.translate()})),this.translate()}translate(e=this.root){for(const t of O("[data-i18n]",e)){const s=t.dataset.i18n;s!==void 0&&D.isTranslationKey(s)&&(t.textContent=this.#e.t(s))}for(const t of O("[data-i18n-placeholder]",e)){const s=t.dataset.i18nPlaceholder;s!==void 0&&D.isTranslationKey(s)&&t.setAttribute("placeholder",this.#e.t(s))}for(const t of O("[data-i18n-title]",e)){const s=t.dataset.i18nTitle;if(s!==void 0&&D.isTranslationKey(s)){const i=this.#e.t(s);t.setAttribute("title",i),t.hasAttribute("data-i18n-aria-label")||t.setAttribute("aria-label",i)}}for(const t of O("[data-i18n-aria-label]",e)){const s=t.dataset.i18nAriaLabel;s!==void 0&&D.isTranslationKey(s)&&t.setAttribute("aria-label",this.#e.t(s))}}}const Pe=new Set(["overview","pipeline","terminal","traces","settings"]);function ue(r){return Pe.has(r)}class q extends k{#e;#t=[];#s=null;#a=null;#i=null;#n=null;constructor(e,t){super(e),this.#e=t}onMount(){this.#t=O("[data-nav-view]",this.root),this.#s=h(".sidebar__heading",this.root),this.#a=h("#nav-badge-errors",this.root),this.#i=h("#nav-badge-traces",this.root),this.#n=h("#nav-badge-files",this.root),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-nav-view]");if(s==null)return;const i=s.dataset.navView;i!==void 0&&ue(i)&&this.#e.store.setActiveView(i)}),this.own(this.#e.store.subscribe("activeView",()=>this.#r())),this.own(this.#e.store.subscribe("errorCount",()=>this.#c())),this.own(this.#e.store.subscribe("traces",()=>this.#c())),this.own(this.#e.store.subscribe("files",()=>this.#c())),this.own(this.#e.i18n.subscribe(()=>this.#o())),this.#r(),this.#c(),this.#o()}#r(){const e=this.#e.store.get("activeView");for(const t of this.#t){const s=t.dataset.navView===e;t.classList.toggle("is-active",s),s?t.setAttribute("aria-current","page"):t.removeAttribute("aria-current")}}#c(){const e=this.#e.store.get("errorCount"),t=this.#e.store.get("traces").length,s=this.#e.store.get("files").length;q.#l(this.#a,e),q.#l(this.#i,t),q.#l(this.#n,s)}#o(){this.#s!==null&&(this.#s.textContent=this.#e.i18n.t("nav.sectionWorkspace"));for(const e of this.#t){const t=e.dataset.navView;if(t===void 0||!ue(t))continue;const s=t==="overview"?"nav.overview":t==="pipeline"?"nav.pipeline":t==="terminal"?"nav.terminal":t==="traces"?"nav.traces":"nav.settings";e.setAttribute("title",this.#e.i18n.t(s))}}static#l(e,t){e!==null&&(t>0?(e.textContent=t>999?"999+":String(t),e.classList.remove("is-empty")):(e.textContent="",e.classList.add("is-empty")))}}const Fe=/^\/(.+)\/([gimsuy]*)$/;function De(r){const e=r.trim();if(e.length===0)return null;const t=Fe.exec(e);if(t!==null){const i=t[1],a=t[2]??"";if(i!==void 0){const o=a.replace(/g/g,"")||"i";try{const l=new RegExp(i,o);return c=>l.test(c)}catch{const l=e.toLowerCase();return c=>c.toLowerCase().includes(l)}}}const s=e.toLowerCase();return i=>i.toLowerCase().includes(s)}function qe(r){const e=[];for(const[t,s]of Object.entries(r.fields))e.push(`${t}=${s}`);return[r.message,r.service,r.node,r.target,r.request_id??"",r.span??"",r.decision??"",r.outcome??"",r.file_path,...e].join(" ")}function Re(r,e){const t=r.service.toLowerCase(),s=r.node.toLowerCase();return e==="storage"?s==="qdrant"||s==="postgres"||s==="storage"||t.includes("qdrant")||t.includes("postgres")||t.includes("storage"):t===e||s===e||t.includes(e)||s.includes(e)}class x{static severityRank(e){switch(e.trim().toUpperCase()){case"TRACE":case"VERBOSE":case"V":return 0;case"DEBUG":case"DBG":case"D":return 1;case"WARN":case"WARNING":case"W":return 3;case"ERROR":case"ERR":case"FATAL":case"FAIL":case"FAILED":case"E":return 4;default:return 2}}static severityCssModifier(e){const t=x.severityRank(e);return t>=4?"error":t===3?"warn":t===1?"debug":t===0?"trace":"info"}static filter(e,t,s){const i=t.service.trim().toLowerCase(),a=i.length>0&&i!=="all",o=t.level==="ALL"?-1:x.severityRank(t.level),l=t.requestId.trim().toLowerCase(),c=t.file.trim().toLowerCase(),d=De(t.search),u=[];for(const p of e)t.category!=="all"&&p.category!==t.category||a&&!Re(p,i)||o>=0&&x.severityRank(p.level)<o||l.length>0&&!(p.request_id?.toLowerCase()??"").includes(l)||c.length>0&&!p.file_path.toLowerCase().includes(c)||t.bookmarksOnly&&!s.has(p.id)||d!==null&&!d(qe(p))||u.push(p);return u}}const Be={smartphone:"i-smartphone",shield:"i-shield",share:"i-radio",scan:"i-cpu",users:"i-layers",database:"i-database","credit-card":"i-credit-card",lock:"i-file-check"};function g(r,e="icon--sm"){return`<svg class="icon ${e}" aria-hidden="true" focusable="false"><use href="#${b(r)}"></use></svg>`}function _e(r){return Be[r]??"i-cpu"}function Y(r){switch(r){case"error":return"live-dot live-dot--error";case"warn":return"live-dot live-dot--warn";case"ok":return"live-dot";case"idle":return"live-dot live-dot--idle"}}function J(r,e){const t=`${r} ${e??""}`.toLowerCase();return t.includes("error")||t.includes("fail")||t.includes("spoof")||t.includes("decline")||t.includes("reject")||t.includes("blocked")?"badge badge--error":t.includes("warn")||t.includes("ambiguous")||t.includes("pending")?"badge badge--warn":t.includes("ok")||t.includes("approved")||t.includes("matched")||t.includes("enrolled")||t.includes("complete")||t.includes("success")?"badge badge--ok":"badge badge--info"}function Te(r){switch(r){case"happy_payment":return"scenario.happyPayment";case"spoof_blocked":return"scenario.spoofBlocked";case"enrollment":return"scenario.enrollment";case"bank_decline":return"scenario.bankDecline";case"clear":return"scenario.clear"}}function X(r){return r===null||!Number.isFinite(r)?"—":`${Math.round(r)} ms`}function ee(r){return r instanceof Error&&r.message.trim().length>0?r.message:String(r)}function Ve(r,e){const t=e?.trim()??"";if(t.length<2||t.startsWith("/"))return n(r);const s=r.toLowerCase(),i=t.toLowerCase(),a=[];let o=0;for(;o<r.length;){const l=s.indexOf(i,o);if(l===-1){a.push(n(r.slice(o)));break}l>o&&a.push(n(r.slice(o,l))),a.push(`<mark class="log-row__hl">${n(r.slice(l,l+t.length))}</mark>`),o=l+t.length}return a.join("")}function $e(r,e){const t=x.severityCssModifier(r.level),s=e.selected?" is-selected":"",i=e.bookmarked?" is-bookmarked":"",a=e.bookmarked?e.i18n.t("terminal.bookmarkRemove"):e.i18n.t("terminal.bookmarkAdd"),o=r.request_id!==null&&r.request_id.trim().length>0?`<button type="button" class="log-row__req" data-action="open-trace" data-request-id="${b(r.request_id)}" title="${b(r.request_id)}">${n(r.request_id)}</button>`:'<span class="log-row__req log-row__req--empty">—</span>',l=Object.entries(r.fields),c=[];r.simulated&&c.push(`<span class="badge badge--gold">${n(e.i18n.t("terminal.simulatedBadge"))}</span>`),r.duration_ms!==null&&c.push(`<span class="log-field-chip"><span class="log-field-chip__key">ms</span><span class="log-field-chip__val">${n(String(Math.round(r.duration_ms)))}</span></span>`),r.decision!==null&&r.decision.length>0&&c.push(`<span class="log-field-chip"><span class="log-field-chip__key">decision</span><span class="log-field-chip__val">${n(r.decision)}</span></span>`),r.outcome!==null&&r.outcome.length>0&&c.push(`<span class="log-field-chip"><span class="log-field-chip__key">outcome</span><span class="log-field-chip__val">${n(r.outcome)}</span></span>`);for(const[u,p]of l.slice(0,8))c.push(`<span class="log-field-chip"><span class="log-field-chip__key">${n(u)}=</span><span class="log-field-chip__val">${n(p)}</span></span>`);const d=c.length>0?`<div class="log-row__fields">${c.join("")}</div>`:"";return`
    <div class="log-row log-row--${t}${s}" data-action="inspect-log" data-log-id="${r.id}" role="listitem">
      <button
        type="button"
        class="log-row__star${i}"
        data-action="toggle-bookmark"
        data-log-id="${r.id}"
        aria-label="${b(a)}"
        title="${b(a)}"
      >${g("i-star","icon--sm")}</button>
      <span class="log-row__ts">${n(K(r.timestamp))}</span>
      <span class="log-row__level log-row__level--${t}">${n(r.level.toUpperCase())}</span>
      <span class="log-row__service" title="${b(r.service)}">${n(r.service)}</span>
      ${o}
      <div class="log-row__body">
        <div class="log-row__msg">${Ve(r.message,e.searchHighlight)}</div>
        ${d}
      </div>
    </div>
  `}async function ke(r,e){try{if(e==="clear")return await r.api.clearSimulation(r.signal),r.store.clearSimulatedEntries(),await r.stream.refreshAll(),r.toast.show(r.i18n.t("toast.simulationCleared"),"info"),null;const t=await r.api.simulate(e,r.signal);await r.stream.refreshAll(),t.request_id.length>0&&(r.store.set("selectedTraceId",t.request_id),r.bus.emit("simulation:triggered",{scenario:e,requestId:t.request_id}));const s=r.i18n.t(Te(e));return r.toast.show(r.i18n.t("toast.simulationStarted",{scenario:s,count:t.entries_generated,requestId:t.request_id}),"ok"),t.request_id}catch(t){return r.toast.show(r.i18n.t("toast.simulationError",{message:ee(t)}),"error"),null}}async function Se(r){const e=!r.store.get("runtimeEnabled");try{const t=await r.api.setRuntimeEnabled(e,r.signal);r.store.setRuntimeEnabled(t.enabled),r.toast.show(r.i18n.t(t.enabled?"toast.runtimeToggledOn":"toast.runtimeToggledOff"),t.enabled?"ok":"warn"),await r.stream.refreshAll()}catch(t){r.toast.show(r.i18n.t("toast.runtimeToggleError",{message:ee(t)}),"error")}}class He extends k{#e;#t=null;#s=null;#a=null;#i=null;#n=null;#r=null;#c=null;#o=null;#l=null;#p=[];#d=!1;constructor(e,t){super(e),this.#e=t}onMount(){this.#t=h("#conn-badge",this.root),this.#s=this.#t?.querySelector(".live-dot")??null,this.#a=h("#conn-text",this.root),this.#i=h("#btn-runtime",this.root),this.#n=h("#runtime-label",this.root),this.#r=h("#btn-theme",this.root),this.#c=this.root.querySelector("#theme-icon-use"),this.#o=h("#theme-label",this.root),this.#l=h(".brand__sub",this.root),this.#p=O("[data-lang]",this.root),this.#i!==null&&this.on(this.#i,"click",()=>{this.#u()}),this.#r!==null&&this.on(this.#r,"click",()=>{this.#e.theme.toggle()}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-lang]");if(s==null)return;const i=s.dataset.lang;i!==void 0&&ye(i)&&this.#e.i18n.setLocale(i)}),this.own(this.#e.store.subscribe("connection",()=>this.#f())),this.own(this.#e.store.subscribe("runtimeEnabled",()=>this.#b())),this.own(this.#e.theme.subscribe(()=>this.#m())),this.own(this.#e.i18n.subscribe(()=>{this.#h()})),this.#h()}async#u(){if(!this.#d){this.#d=!0,this.#i!==null&&(this.#i.disabled=!0);try{await Se(this.#e)}finally{this.#d=!1,this.#i!==null&&(this.#i.disabled=!1)}}}#h(){this.#g(),this.#f(),this.#b(),this.#m(),this.#w()}#g(){this.#l!==null&&(this.#l.textContent=this.#e.i18n.t("nav.brandSubtitle"))}#f(){const e=this.#e.store.get("connection");if(this.#t!==null&&(this.#t.classList.toggle("is-live",e==="live"),this.#t.classList.toggle("is-paused",e==="paused"||e==="polling"),this.#t.classList.toggle("is-error",e==="offline")),this.#s!==null&&(this.#s.className=e==="live"?"live-dot":e==="offline"?"live-dot live-dot--error":e==="paused"?"live-dot live-dot--idle":"live-dot live-dot--warn"),this.#a!==null)switch(e){case"live":this.#a.textContent=this.#e.i18n.t("topbar.statusLive");break;case"polling":this.#a.textContent=this.#e.i18n.t("topbar.statusPolling");break;case"paused":this.#a.textContent=this.#e.i18n.t("topbar.statusPaused");break;case"offline":this.#a.textContent=this.#e.i18n.t("topbar.statusOffline");break}}#b(){const e=this.#e.store.get("runtimeEnabled");this.#i!==null&&(this.#i.classList.toggle("is-enabled",e),this.#i.classList.toggle("is-disabled",!e),this.#i.setAttribute("aria-pressed",e?"true":"false")),this.#n!==null&&(this.#n.textContent=this.#e.i18n.t(e?"topbar.runtimeOn":"topbar.runtimeOff"))}#m(){const e=this.#e.theme.theme==="dark";if(this.#c!==null&&this.#c.setAttribute("href",e?"#i-sun":"#i-moon"),this.#o!==null&&(this.#o.textContent=this.#e.i18n.t(e?"topbar.themeDark":"topbar.themeLight")),this.#r!==null){const t=this.#e.i18n.t("topbar.themeToggle");this.#r.setAttribute("aria-label",t),this.#r.setAttribute("title",t)}}#w(){const e=this.#e.i18n.locale;for(const t of this.#p){const s=t.dataset.lang===e;t.classList.toggle("is-active",s),t.setAttribute("aria-pressed",s?"true":"false")}}}const L=[{id:"android-pos",step:"01",icon:"smartphone",row:1,col:1,titleKey:"node.androidPos.title",subtitleKey:"node.androidPos.subtitle",filterService:"android-pos"},{id:"gateway",step:"02",icon:"shield",row:1,col:2,titleKey:"node.gateway.title",subtitleKey:"node.gateway.subtitle",filterService:"gateway"},{id:"nats",step:"03",icon:"share",row:1,col:3,titleKey:"node.nats.title",subtitleKey:"node.nats.subtitle",filterService:"nats"},{id:"biometric-worker",step:"04",icon:"scan",row:1,col:4,titleKey:"node.biometricWorker.title",subtitleKey:"node.biometricWorker.subtitle",filterService:"biometric-worker"},{id:"identity-service",step:"05",icon:"users",row:2,col:1,titleKey:"node.identityService.title",subtitleKey:"node.identityService.subtitle",filterService:"identity-service"},{id:"storage",step:"06",icon:"database",row:2,col:2,titleKey:"node.storage.title",subtitleKey:"node.storage.subtitle",filterService:"storage"},{id:"payment-adapter",step:"07",icon:"credit-card",row:2,col:3,titleKey:"node.paymentAdapter.title",subtitleKey:"node.paymentAdapter.subtitle",filterService:"payment-adapter"},{id:"audit-service",step:"08",icon:"lock",row:2,col:4,titleKey:"node.auditService.title",subtitleKey:"node.auditService.subtitle",filterService:"audit-service"}],R=[{id:"android-pos->gateway",from:"android-pos",to:"gateway",protocol:"HTTPS mTLS"},{id:"gateway->nats",from:"gateway",to:"nats",protocol:"NATS Protobuf"},{id:"nats->biometric-worker",from:"nats",to:"biometric-worker",protocol:"NATS RPC"},{id:"biometric-worker->identity-service",from:"biometric-worker",to:"identity-service",protocol:"NATS Protobuf"},{id:"identity-service->storage",from:"identity-service",to:"storage",protocol:"Qdrant / SQL"},{id:"identity-service->payment-adapter",from:"identity-service",to:"payment-adapter",protocol:"NATS JetStream"},{id:"payment-adapter->audit-service",from:"payment-adapter",to:"audit-service",protocol:"JetStream Event"}],je={"android-pos":"android-pos",android_pos:"android-pos",android:"android-pos",gateway:"gateway",nats:"nats","biometric-worker":"biometric-worker",biometric_worker:"biometric-worker","identity-service":"identity-service",identity_service:"identity-service",qdrant:"storage",postgres:"storage",postgresql:"storage",storage:"storage","payment-adapter":"payment-adapter",payment_adapter:"payment-adapter","audit-service":"audit-service",audit_service:"audit-service"};function W(r){const e=r.trim().toLowerCase();if(e.length===0||e==="tooling")return null;const t=je[e];return t!==void 0?t:e.includes("qdrant")||e.includes("postgres")||e.includes("sqlx")||e.includes("storage")?"storage":e.includes("android")||e.includes("bestshot")?"android-pos":e.includes("biometric")||e.includes("minifasnet")||e.includes("sface")?"biometric-worker":e.includes("identity")?"identity-service":e.includes("payment")||e.includes("bank")?"payment-adapter":e.includes("audit")?"audit-service":e.includes("gateway")?"gateway":e.includes("nats")||e.includes("jetstream")?"nats":null}function Q(r,e,t){const s=W(r);if(s!==null)return s;const i=W(e);return i!==null?i:W(t)}const Je=10,Ke=4;class We extends k{#e;#t=!1;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"click",t=>{const i=(t.target instanceof Element?t.target:null)?.closest("[data-action]");if(i==null)return;switch(i.dataset.action){case"simulate-happy":this.#s();break;case"open-terminal":this.#e.store.setActiveView("terminal");break;case"open-pipeline":this.#e.store.setActiveView("pipeline");break;case"open-traces":this.#e.store.setActiveView("traces");break;case"open-service":{const o=i.dataset.service;o!==void 0&&o.length>0&&this.#e.store.openServiceInTerminal(o);break}case"inspect-log":{const o=i.dataset.logId,l=o!==void 0?Number(o):Number.NaN;Number.isFinite(l)&&this.#e.store.openLogInspector(l);break}case"open-trace":{const o=i.dataset.requestId;o!==void 0&&o.length>0&&this.#e.store.openTrace(o);break}}});const e=()=>{this.#e.store.get("activeView")==="overview"&&this.#a()};this.own(this.#e.store.subscribe("activeView",e)),this.own(this.#e.store.subscribe("entries",e)),this.own(this.#e.store.subscribe("traces",e)),this.own(this.#e.store.subscribe("files",e)),this.own(this.#e.store.subscribe("logLevel",e)),this.own(this.#e.store.subscribe("nodeMetrics",e)),this.own(this.#e.store.subscribe("errorCount",e)),this.own(this.#e.store.subscribe("warnCount",e)),this.own(this.#e.i18n.subscribe(()=>this.#a())),this.#a()}async#s(){if(!this.#t){this.#t=!0,this.#a();try{await ke(this.#e,"happy_payment")}finally{this.#t=!1,this.#a()}}}#a(){const{store:e,i18n:t}=this.#e,s=e.get("entries"),i=e.get("traces"),a=e.get("files"),o=e.get("logLevel"),l=e.get("errorCount"),c=e.get("warnCount"),d=e.get("nodeMetrics"),u=e.get("outDirectory"),p=[];for(let f=s.length-1;f>=0&&p.length<Je;f-=1){const _=s[f];_!==void 0&&x.severityRank(_.level)>=3&&p.push(_)}const v=o.local===o.docker?o.local.toUpperCase():`${o.local.toUpperCase()} / ${o.docker.toUpperCase()}`,m=L.map(f=>{const _=d[f.id],E=Y(_.status),S=[];if(_.errorCount>0&&S.push(`<span class="badge badge--error">${_.errorCount} ${n(t.t("pipeline.errors"))}</span>`),_.warnCount>0&&S.push(`<span class="badge badge--warn">${_.warnCount} ${n(t.t("pipeline.warnings"))}</span>`),S.length===0){const M=_.status==="ok"?"pipeline.legendOk":"pipeline.legendIdle",N=_.status==="ok"?"badge--ok":"badge--neutral";S.push(`<span class="badge ${N}">${n(t.t(M))}</span>`)}return`
        <button
          type="button"
          class="service-card tile tile--interactive"
          data-action="open-service"
          data-service="${b(f.filterService)}"
        >
          <div class="service-card__head">
            <div class="service-card__ident">
              <span class="service-card__icon">${g(_e(f.icon),"icon--md")}</span>
              <div class="service-card__titles">
                <span class="service-card__name">${n(t.t(f.titleKey))}</span>
                <span class="service-card__role">${n(t.t(f.subtitleKey))}</span>
              </div>
            </div>
            <span class="${E}" aria-hidden="true"></span>
          </div>

          <div class="service-card__metrics">
            <div class="service-card__stat">
              <span class="service-card__stat-label">${n(t.t("pipeline.requests"))}</span>
              <span class="service-card__stat-val">${_.count}</span>
            </div>
            <div class="service-card__stat">
              <span class="service-card__stat-label">${n(t.t("pipeline.latency"))}</span>
              <span class="service-card__stat-val">${n(X(_.lastLatencyMs))}</span>
            </div>
          </div>

          <div class="service-card__foot">
            <div class="service-card__chips">${S.join("")}</div>
            <span class="text-mono text-muted">${n(t.t("pipeline.stepLabel",{step:f.step}))}</span>
          </div>
        </button>
      `}).join(""),y=p.length===0?`
          <div class="empty-state">
            <span class="empty-state__icon">${g("i-check-circle","icon--md")}</span>
            <p class="empty-state__title">${n(t.t("terminal.emptyTitle"))}</p>
          </div>
        `:`
          <div class="alert-list">
            ${p.map(f=>{const _=x.severityRank(f.level)>=4,E=_?"alert-row--error":"alert-row--warn",S=_?"badge--error":"badge--warn";return`
                  <div
                    class="alert-row ${E}"
                    data-action="inspect-log"
                    data-log-id="${f.id}"
                    role="button"
                    tabindex="0"
                  >
                    <div class="alert-row__main">
                      <div class="alert-row__meta">
                        <span class="badge ${S}">${n(f.level.toUpperCase())}</span>
                        <span>${n(K(f.timestamp))}</span>
                        <span>${n(f.service)}</span>
                        ${f.request_id!==null?`<span class="text-accent">${n(f.request_id)}</span>`:""}
                      </div>
                      <div class="alert-row__msg">${n(f.message)}</div>
                    </div>
                  </div>
                `}).join("")}
          </div>
        `,w=i.length===0?`
          <div class="empty-state">
            <span class="empty-state__icon">${g("i-activity","icon--md")}</span>
            <p class="empty-state__text">${n(t.t("overview.recentTracesEmpty"))}</p>
          </div>
        `:`
          <div class="recent-flows-grid">
            ${i.slice(0,Ke).map(f=>{const _=J(f.status,f.outcome),E=f.outcome??f.status;return`
                  <div
                    class="flow-card tile tile--interactive"
                    data-action="open-trace"
                    data-request-id="${b(f.request_id)}"
                    role="button"
                    tabindex="0"
                  >
                    <div class="flow-card__head">
                      <span class="flow-card__id">${n(f.request_id)}</span>
                      <span class="${_}">${n(E)}</span>
                    </div>
                    <div class="flow-card__summary">${n(f.flow_kind)} · ${n(f.current_node)}</div>
                    <div class="flow-card__meta">
                      <span>${n(t.t("traces.hopsCount",{count:f.hops.length}))}</span>
                      <span>${Math.round(f.total_duration_ms)} ms</span>
                    </div>
                  </div>
                `}).join("")}
          </div>
        `;this.root.innerHTML=`
      <header class="overview-hero">
        <div class="overview-hero__copy">
          <h1 class="overview-hero__title">${n(t.t("overview.title"))}</h1>
          <p class="overview-hero__desc">${n(t.t("overview.subtitle"))}</p>
          <div class="overview-hero__meta">
            <span class="badge badge--info">${n(t.t("settings.outDirLabel"))}: ${n(u)}</span>
            <span class="badge badge--neutral">${n(t.t("overview.kpiLogLevel"))}: ${n(v)}</span>
          </div>
        </div>
        <div class="overview-hero__actions">
          <button type="button" class="btn btn--gold" data-action="simulate-happy" ${this.#t?"disabled":""}>
            ${g("i-zap","icon--sm")}
            <span>${n(t.t("nav.quickSimulate"))}</span>
          </button>
          <button type="button" class="btn btn--primary" data-action="open-terminal">
            ${g("i-terminal","icon--sm")}
            <span>${n(t.t("overview.openInTerminal"))}</span>
          </button>
          <button type="button" class="btn" data-action="open-pipeline">
            ${g("i-git-branch","icon--sm")}
            <span>${n(t.t("overview.viewPipeline"))}</span>
          </button>
        </div>
      </header>

      <section class="grid-kpis" aria-label="KPI summary">
        <article class="kpi-card kpi-card--teal tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${n(t.t("overview.kpiTotalEntries"))}</span>
            <span class="kpi-card__icon">${g("i-terminal","icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${s.length}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${n(t.t("overview.entriesCount",{count:s.length}))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--sky tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${n(t.t("overview.kpiActiveTraces"))}</span>
            <span class="kpi-card__icon">${g("i-activity","icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${i.length}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${n(t.t("overview.recentTracesTitle"))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--rose tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${n(t.t("overview.kpiErrors"))}</span>
            <span class="kpi-card__icon">${g("i-alert-triangle","icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${l}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${n(t.t("topbar.errors"))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--amber tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${n(t.t("overview.kpiWarnings"))}</span>
            <span class="kpi-card__icon">${g("i-alert-triangle","icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${c}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${n(t.t("topbar.warnings"))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--teal tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${n(t.t("overview.kpiFiles"))}</span>
            <span class="kpi-card__icon">${g("i-folder","icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${a.length}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${n(t.t("overview.filesCount",{count:a.length}))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--sky tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${n(t.t("overview.kpiLogLevel"))}</span>
            <span class="kpi-card__icon">${g("i-sliders","icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${n(o.local.toUpperCase())}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${n(t.t("settings.dockerLevel"))}: ${n(o.docker.toUpperCase())}</span>
          </div>
        </article>
      </section>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${n(t.t("pipeline.liveFlow"))}</span>
            <h2 class="panel__title">${n(t.t("overview.servicesTitle"))}</h2>
          </div>
          <div class="panel__actions">
            <button type="button" class="btn btn--sm btn--ghost" data-action="open-pipeline">
              <span>${n(t.t("overview.viewPipeline"))}</span>
              ${g("i-arrow-right","icon--sm")}
            </button>
          </div>
        </div>
        <div class="panel__body">
          <div class="grid-services">${m}</div>
        </div>
      </section>

      <div class="grid-two-col">
        <section class="panel">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${n(t.t("topbar.warnings"))} / ${n(t.t("topbar.errors"))}</span>
              <h2 class="panel__title">${n(t.t("topbar.warnings"))} &amp; ${n(t.t("topbar.errors"))}</h2>
            </div>
            <div class="panel__actions">
              <button type="button" class="btn btn--sm btn--ghost" data-action="open-terminal">
                <span>${n(t.t("overview.openInTerminal"))}</span>
                ${g("i-arrow-right","icon--sm")}
              </button>
            </div>
          </div>
          <div class="panel__body panel__body--flush">${y}</div>
        </section>

        <section class="panel">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${n(t.t("traces.listTitle"))}</span>
              <h2 class="panel__title">${n(t.t("overview.recentTracesTitle"))}</h2>
            </div>
            <div class="panel__actions">
              <button type="button" class="btn btn--sm btn--ghost" data-action="open-traces">
                <span>${n(t.t("overview.viewAllTraces"))}</span>
                ${g("i-arrow-right","icon--sm")}
              </button>
            </div>
          </div>
          <div class="panel__body">${w}</div>
        </section>
      </div>
    `}}const F="http://www.w3.org/2000/svg",U=460,Ue=850;class ze{#e;#t;#s;#a=null;#i=null;#n=null;#r=new Map;#c=[];#o=null;#l=new Map;#p=!1;#d=!1;#u=null;constructor(e,t,s){this.#e=e,this.#t=t,this.#s=s,this.#h(),this.#g(),this.recompute()}get isAnimating(){return this.#p}recompute(){if(this.#d||this.#a===null)return;const e=this.#e.getBoundingClientRect();if(e.width<=0||e.height<=0)return;this.#t.setAttribute("viewBox",`0 0 ${e.width} ${e.height}`),this.#t.setAttribute("width",String(e.width)),this.#t.setAttribute("height",String(e.height));const t=new Map;for(const[i,a]of this.#r)t.set(i,a.pathEl.getAttribute("class")??"pipeline-edge");this.#a.innerHTML="",this.#r.clear();const s=this.#f();for(const i of s){const a=this.#m(i.from),o=this.#m(i.to);if(a===null||o===null)continue;const l=this.#w(a.getBoundingClientRect(),o.getBoundingClientRect(),e,i),c=document.createElementNS(F,"path");c.setAttribute("d",l),c.setAttribute("class",t.get(i.id)??"pipeline-edge"),c.setAttribute("marker-end","url(#pipeline-arrow)"),c.dataset.edgeId=i.id,this.#a.appendChild(c);let d=0;try{d=c.getTotalLength()}catch{d=120}this.#r.set(i.id,{id:i.id,from:i.from,to:i.to,pathEl:c,length:d})}}setStaticHighlight(e,t){this.#v();const s=new Set(e),i=e[e.length-1];for(const a of L){const o=this.#m(a.id);o!==null&&s.has(a.id)&&(a.id===i&&t==="error"?o.classList.add("is-error"):a.id===i&&t==="warn"?o.classList.add("is-warn"):o.classList.add("is-active"))}for(let a=0;a<e.length-1;a+=1){const o=e[a],l=e[a+1];if(o===void 0||l===void 0)continue;const c=this.#r.get(`${o}->${l}`);if(c!==void 0){const d=a===e.length-2,u=d&&t==="error"?"is-error":d&&t==="warn"?"is-warn":"is-active";c.pathEl.classList.add(u),c.pathEl.setAttribute("marker-end","url(#pipeline-arrow-active)")}}}animateFlow(e,t="ok"){if(this.#d)return;this.stopAnimation();const s=e.length>=2?e:L.map(d=>d.id);this.#b(s),this.recompute(),this.#v();const i=performance.now(),a=[];for(let d=0;d<s.length-1;d+=1){const u=s[d],p=s[d+1];if(u===void 0||p===void 0||u===p)continue;const v=`${u}->${p}`,m=i+a.length*U,y=d===s.length-2;a.push({from:u,to:p,edgeId:v,startTime:m,endTime:m+U,isFailure:y&&(t==="error"||t==="warn")})}if(a.length===0)return;const o=s[0];o!==void 0&&this.#T(o,"active"),this.#y(!0);const l=new Set,c=d=>{if(this.#d||!this.#p||this.#i===null)return;this.#i.innerHTML="";let u=!0;for(const p of a){const v=this.#r.get(p.edgeId);if(v===void 0)continue;if(d<p.startTime){u=!1;continue}const m=Math.min(1,(d-p.startTime)/U);if(m<1)u=!1,v.pathEl.classList.add(p.isFailure?t==="error"?"is-error":"is-warn":"is-active"),v.pathEl.setAttribute("marker-end","url(#pipeline-arrow-active)"),this.#$(v.pathEl,v.length,m);else{v.pathEl.classList.add(p.isFailure?t==="error"?"is-error":"is-warn":"is-active"),v.pathEl.setAttribute("marker-end","url(#pipeline-arrow-active)");const y=`${p.startTime}:${p.to}`;if(!l.has(y)){l.add(y);const w=p.isFailure?t==="error"?"error":"warn":"active";this.#T(p.to,w)}}}if(u){this.#i.innerHTML="",this.#o=null,this.#y(!1);return}this.#o=requestAnimationFrame(c)};this.#o=requestAnimationFrame(c)}stopAnimation(){this.#o!==null&&(cancelAnimationFrame(this.#o),this.#o=null),this.#i!==null&&(this.#i.innerHTML=""),this.#y(!1)}destroy(){this.#d=!0,this.stopAnimation();for(const e of this.#l.values())clearTimeout(e);this.#l.clear(),this.#n!==null&&(this.#n.disconnect(),this.#n=null),this.#u!==null&&(window.removeEventListener("resize",this.#u),this.#u=null)}#h(){this.#t.innerHTML=`
      <defs>
        <marker
          id="pipeline-arrow"
          viewBox="0 0 10 10"
          refX="8"
          refY="5"
          markerWidth="6"
          markerHeight="6"
          orient="auto-start-reverse"
        >
          <path d="M 1 1.5 L 8.5 5 L 1 8.5 z" fill="var(--pipeline-connector)"></path>
        </marker>
        <marker
          id="pipeline-arrow-active"
          viewBox="0 0 10 10"
          refX="8"
          refY="5"
          markerWidth="6.5"
          markerHeight="6.5"
          orient="auto-start-reverse"
        >
          <path d="M 1 1.5 L 8.5 5 L 1 8.5 z" fill="var(--pipeline-connector-active)"></path>
        </marker>
      </defs>
    `,this.#a=document.createElementNS(F,"g"),this.#a.setAttribute("class","pipeline-edges-layer"),this.#i=document.createElementNS(F,"g"),this.#i.setAttribute("class","pipeline-particles-layer"),this.#t.appendChild(this.#a),this.#t.appendChild(this.#i)}#g(){typeof ResizeObserver<"u"&&(this.#n=new ResizeObserver(()=>{this.recompute()}),this.#n.observe(this.#e)),this.#u=()=>{this.recompute()},window.addEventListener("resize",this.#u)}#f(){return this.#c.length===0?R:[...R,...this.#c]}#b(e){const t=new Set(R.map(i=>i.id)),s=[];for(let i=0;i<e.length-1;i+=1){const a=e[i],o=e[i+1];if(a===void 0||o===void 0||a===o)continue;const l=`${a}->${o}`;t.has(l)||(t.add(l),s.push({id:l,from:a,to:o,protocol:"NATS"}))}this.#c=s}#m(e){return this.#e.querySelector(`.pipeline-card[data-node-id="${e}"]`)}#w(e,t,s,i){const a=e.left-s.left,o=e.right-s.left,l=e.top-s.top,c=e.bottom-s.top,d=(a+o)/2,u=(l+c)/2,p=t.left-s.left,v=t.right-s.left,m=t.top-s.top,y=t.bottom-s.top,w=(p+v)/2,f=(m+y)/2,_=Math.abs(u-f)<48,E=p-o;if(_&&E>4&&E<e.width*.75){const T=o,$=u,A=p-2,C=f,I=Math.max(16,(A-T)*.48);return`M ${T} ${$} C ${T+I} ${$}, ${A-I} ${C}, ${A} ${C}`}if(_&&Math.abs(w-d)>=e.width*1.2){const T=d,$=w;if(i.from==="identity-service"&&i.to==="payment-adapter"){const ae=l,ne=m-2,re=28;return`M ${T} ${ae} C ${T} ${ae-re}, ${$} ${ne-re}, ${$} ${ne}`}const C=c,I=y+2,ie=26;return`M ${T} ${C} C ${T} ${C+ie}, ${$} ${I+ie}, ${$} ${I}`}if(_&&a>v){const T=a,$=u,A=v+2,C=f,I=Math.max(16,(T-A)*.48);return`M ${T} ${$} C ${T-I} ${$}, ${A+I} ${C}, ${A} ${C}`}if(m>=c-8){const T=d,$=c,A=w,C=m-2,I=($+C)/2;return`M ${T} ${$} C ${T} ${I}, ${A} ${I}, ${A} ${C}`}const S=d,M=l,N=w,P=y+2,se=(M+P)/2;return`M ${S} ${M} C ${S} ${se}, ${N} ${se}, ${N} ${P}`}#$(e,t,s){if(this.#i===null||t<=0)return;const i=[.1,.05,0],a=[2.6,3.8,5.2],o=[.28,.55,1];for(let l=0;l<i.length;l+=1){const c=i[l]??0,d=Math.max(0,Math.min(1,s-c)),u=e.getPointAtLength(d*t);if(l===i.length-1){const v=document.createElementNS(F,"circle");v.setAttribute("cx",u.x.toFixed(1)),v.setAttribute("cy",u.y.toFixed(1)),v.setAttribute("r","11"),v.setAttribute("class","pipeline-particle-halo"),this.#i.appendChild(v)}const p=document.createElementNS(F,"circle");p.setAttribute("cx",u.x.toFixed(1)),p.setAttribute("cy",u.y.toFixed(1)),p.setAttribute("r",String(a[l]??4)),p.setAttribute("opacity",String(o[l]??1)),p.setAttribute("class","pipeline-particle"),this.#i.appendChild(p)}}#T(e,t){const s=this.#m(e);if(s===null)return;s.classList.remove("is-pulse"),t==="error"?s.classList.add("is-error"):t==="warn"?s.classList.add("is-warn"):s.classList.add("is-active"),s.offsetWidth,s.classList.add("is-pulse");const i=this.#l.get(e);i!==void 0&&clearTimeout(i);const a=setTimeout(()=>{s.classList.remove("is-pulse"),this.#l.delete(e)},Ue);this.#l.set(e,a)}#v(){for(const e of this.#r.values())e.pathEl.classList.remove("is-active","is-warn","is-error"),e.pathEl.setAttribute("marker-end","url(#pipeline-arrow)");for(const e of L)this.#m(e.id)?.classList.remove("is-active","is-pulse","is-warn","is-error")}#y(e){this.#p!==e&&(this.#p=e,this.#s?.(e))}}const pe=["happy_payment","spoof_blocked","enrollment","bank_decline"];function Ge(r){if(r===null)return L.map(t=>t.id);const e=[];for(const t of r.hops){const s=Q(t.node,t.service,t.operation);s!==null&&e[e.length-1]!==s&&e.push(s)}return e.length>=2?e:L.map(t=>t.id)}function Ye(r){if(r===null)return"ok";const e=`${r.status} ${r.outcome??""}`.toLowerCase();return e.includes("error")||e.includes("fail")||e.includes("spoof")||e.includes("decline")||e.includes("blocked")?"error":e.includes("warn")||e.includes("ambiguous")?"warn":"ok"}function Xe(r){const e=R.find(s=>s.to===r);return e!==void 0?e.protocol:R.find(s=>s.from===r)?.protocol??"HTTPS mTLS"}class Qe extends k{#e;#t=null;#s="happy_payment";#a=null;#i=!1;#n=!1;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"change",e=>{const t=e.target instanceof HTMLSelectElement?e.target:null;if(t!==null&&t.dataset.role==="scenario-select"){const s=t.value;pe.includes(s)&&(this.#s=s)}}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null)return;switch(s.dataset.action){case"simulate":this.#r(this.#s);break;case"clear-sim":this.#r("clear");break;case"animate":this.#c();break;case"open-service":{const a=s.dataset.service;a!==void 0&&a.length>0&&this.#e.store.openServiceInTerminal(a);break}case"select-flow":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&(this.#a=a,this.#e.store.set("selectedTraceId",a),this.#u(),this.#o(a));break}case"open-waterfall":{e.stopPropagation();const a=s.dataset.requestId;a!==void 0&&a.length>0&&this.#e.store.openTrace(a);break}}}),this.own(this.#e.bus.on("pipeline:animate",({requestId:e})=>{e!==null&&(this.#a=e),requestAnimationFrame(()=>{this.#t?.recompute(),this.#o(this.#a)})})),this.own(this.#e.bus.on("simulation:triggered",({requestId:e})=>{this.#a=e,this.#e.store.get("activeView")==="pipeline"&&(this.#p(),requestAnimationFrame(()=>{this.#t?.recompute(),this.#o(e)}))})),this.own(this.#e.store.subscribe("activeView",e=>{e==="pipeline"&&(this.#p(),requestAnimationFrame(()=>{this.#t?.recompute()}))})),this.own(this.#e.store.subscribe("nodeMetrics",()=>{this.#e.store.get("activeView")==="pipeline"&&this.#d()})),this.own(this.#e.store.subscribe("traces",()=>{this.#e.store.get("activeView")==="pipeline"&&this.#u()})),this.own(this.#e.i18n.subscribe(()=>{this.#l()})),this.#l()}onDestroy(){this.#t?.destroy(),this.#t=null}async#r(e){if(!this.#i){this.#i=!0,this.#h();try{const t=await ke(this.#e,e);this.#p(),t!==null?(this.#a=t,requestAnimationFrame(()=>{this.#t?.recompute(),this.#o(t)})):this.#t?.stopAnimation()}finally{this.#i=!1,this.#h()}}}#c(){if(this.#t!==null){if(this.#t.isAnimating){this.#t.stopAnimation();return}this.#o(this.#a)}}#o(e){if(this.#t===null)return;const t=this.#e.store.get("traces"),s=(e!==null?t.find(o=>o.request_id===e):void 0)??t[0]??null,i=Ge(s),a=Ye(s);this.#t.animateFlow(i,a)}#l(){this.#t?.destroy(),this.#t=null;const{i18n:e,store:t}=this.#e,s=t.get("nodeMetrics"),i=pe.map(c=>{const d=c===this.#s?" selected":"";return`<option value="${b(c)}"${d}>${n(e.t(Te(c)))}</option>`}).join(""),a=L.map(c=>{const d=s[c.id],u=Y(d.status),p=Xe(c.id);return`
        <article
          class="pipeline-card tile tile--interactive"
          data-node-id="${b(c.id)}"
          data-action="open-service"
          data-service="${b(c.filterService)}"
          role="button"
          tabindex="0"
        >
          <div class="pipeline-card__top">
            <span class="pipeline-card__step">${n(c.step)}</span>
            <span class="pipeline-card__icon">${g(_e(c.icon),"icon--md")}</span>
            <span class="${u}" data-metric-dot="${b(c.id)}" aria-hidden="true"></span>
          </div>

          <div class="pipeline-card__body">
            <h3 class="pipeline-card__title">${n(e.t(c.titleKey))}</h3>
            <p class="pipeline-card__role">${n(e.t(c.subtitleKey))}</p>
            <span class="pipeline-card__proto">${n(p)}</span>
          </div>

          <div class="pipeline-card__metrics">
            <div class="pipeline-card__metric-group">
              <span class="pipeline-card__events" data-metric-count="${b(c.id)}">${d.count} ${n(e.t("pipeline.requests"))}</span>
            </div>
            <span class="pipeline-card__latency" data-metric-latency="${b(c.id)}">${n(X(d.lastLatencyMs))}</span>
          </div>
        </article>
      `}).join("");this.root.innerHTML=`
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${n(e.t("pipeline.title"))}</h1>
          <p class="view-header__subtitle">${n(e.t("pipeline.subtitle"))}</p>
        </div>
      </header>

      <div class="pipeline-toolbar">
        <div class="pipeline-toolbar__group">
          <label class="pipeline-toolbar__label" for="pipeline-scenario-select">${n(e.t("nav.sectionActions"))}</label>
          <select id="pipeline-scenario-select" class="pipeline-toolbar__select" data-role="scenario-select">
            ${i}
          </select>
          <button type="button" class="btn btn--gold" data-action="simulate" data-role="btn-simulate">
            ${g("i-zap","icon--sm")}
            <span>${n(e.t("nav.quickSimulate"))}</span>
          </button>
        </div>

        <div class="pipeline-toolbar__group">
          <button type="button" class="btn btn--primary" data-action="animate" data-role="btn-animate">
            ${g("i-play","icon--sm")}
            <span data-role="animate-label">${n(e.t("pipeline.animateFlow"))}</span>
          </button>
          <button type="button" class="btn btn--ghost" data-action="clear-sim" data-role="btn-clear">
            ${g("i-trash","icon--sm")}
            <span>${n(e.t("scenario.clear"))}</span>
          </button>
        </div>
      </div>

      <section class="pipeline-stage">
        <div class="pipeline-stage__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${n(e.t("pipeline.title"))}</span>
            <h2 class="panel__title">${n(e.t("pipeline.liveFlow"))}</h2>
          </div>
          <div class="flex-row flex-wrap gap-3">
            <span class="badge badge--neutral"><span class="live-dot live-dot--idle"></span>${n(e.t("pipeline.legendIdle"))}</span>
            <span class="badge badge--ok"><span class="live-dot"></span>${n(e.t("pipeline.legendOk"))}</span>
            <span class="badge badge--warn"><span class="live-dot live-dot--warn"></span>${n(e.t("pipeline.legendWarn"))}</span>
            <span class="badge badge--error"><span class="live-dot live-dot--error"></span>${n(e.t("pipeline.legendError"))}</span>
          </div>
        </div>

        <div class="pipeline-stage__canvas" data-role="pipeline-canvas">
          <svg class="pipeline-svg-overlay" data-role="pipeline-svg" aria-hidden="true"></svg>
          <div class="pipeline-rows">${a}</div>
        </div>
      </section>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${n(e.t("traces.listTitle"))}</span>
            <h2 class="panel__title">${n(e.t("overview.recentTracesTitle"))}</h2>
          </div>
        </div>
        <div class="panel__body" data-role="recent-flows"></div>
      </section>
    `;const o=h("[data-role='pipeline-canvas']",this.root),l=this.root.querySelector("[data-role='pipeline-svg']");o!==null&&l!==null&&(this.#t=new ze(o,l,c=>{this.#n=c,this.#h()})),this.#u(),this.#h()}#p(){this.#d(),this.#u()}#d(){const e=this.#e.store.get("nodeMetrics"),t=this.#e.i18n.t("pipeline.requests");for(const s of L){const i=e[s.id],a=h(`[data-metric-count="${s.id}"]`,this.root),o=h(`[data-metric-latency="${s.id}"]`,this.root),l=h(`[data-metric-dot="${s.id}"]`,this.root);a!==null&&(a.textContent=`${i.count} ${t}`),o!==null&&(o.textContent=X(i.lastLatencyMs)),l!==null&&(l.className=Y(i.status))}}#u(){const e=h("[data-role='recent-flows']",this.root);if(e===null)return;const t=this.#e.store.get("traces"),{i18n:s}=this.#e;if(t.length===0){e.innerHTML=`
        <div class="empty-state">
          <span class="empty-state__icon">${g("i-git-branch","icon--md")}</span>
          <p class="empty-state__text">${n(s.t("pipeline.noHops"))}</p>
        </div>
      `;return}const i=this.#a??this.#e.store.get("selectedTraceId");e.innerHTML=`
      <div class="recent-flows-grid">
        ${t.slice(0,12).map(a=>{const o=a.request_id===i,l=J(a.status,a.outcome),c=a.outcome??a.status;return`
              <article
                class="flow-card tile tile--interactive${o?" is-selected":""}"
                data-action="select-flow"
                data-request-id="${b(a.request_id)}"
                role="button"
                tabindex="0"
              >
                <div class="flow-card__head">
                  <span class="flow-card__id">${n(a.request_id)}</span>
                  <span class="${l}">${n(c)}</span>
                </div>
                <div class="flow-card__summary">
                  ${n(a.flow_kind)} · ${n(s.t("traces.hopsCount",{count:a.hops.length}))} · ${Math.round(a.total_duration_ms)} ms
                </div>
                <div class="flow-card__meta">
                  <span>${n(a.current_node)}</span>
                  <button
                    type="button"
                    class="btn btn--sm btn--ghost"
                    data-action="open-waterfall"
                    data-request-id="${b(a.request_id)}"
                  >
                    <span>${n(s.t("overview.inspectTrace"))}</span>
                    ${g("i-arrow-right","icon--sm")}
                  </button>
                </div>
              </article>
            `}).join("")}
      </div>
    `}#h(){const e=h("[data-role='btn-simulate']",this.root),t=h("[data-role='btn-clear']",this.root),s=h("[data-role='animate-label']",this.root);e!==null&&(e.disabled=this.#i),t!==null&&(t.disabled=this.#i),s!==null&&(s.textContent=this.#e.i18n.t(this.#n?"pipeline.stopAnimation":"pipeline.animateFlow"))}}const Ze=[{level:"off",titleKey:"level.off",descKey:"level.offDesc"},{level:"important",titleKey:"level.important",descKey:"level.importantDesc"},{level:"all",titleKey:"level.all",descKey:"level.allDesc"}],et=[{scope:"both",labelKey:"settings.scopeBoth"},{scope:"local",labelKey:"settings.scopeLocal"},{scope:"docker",labelKey:"settings.scopeDocker"}];function tt(r){return r==="off"||r==="important"||r==="all"}function st(r){return r==="both"||r==="local"||r==="docker"}class it extends k{#e;#t="both";#s=!1;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"click",t=>{const i=(t.target instanceof Element?t.target:null)?.closest("[data-action]");if(i==null)return;switch(i.dataset.action){case"toggle-runtime":this.#a();break;case"set-scope":{const o=i.dataset.scope;o!==void 0&&st(o)&&(this.#t=o,this.#n());break}case"set-level":{const o=i.dataset.level;o!==void 0&&tt(o)&&this.#i(o);break}case"open-file":{const o=i.dataset.filePath;o!==void 0&&o.length>0&&this.#e.store.openFileInTerminal(o);break}case"refresh-all":this.#e.stream.refreshAll();break}});const e=()=>{this.#e.store.get("activeView")==="settings"&&this.#n()};this.own(this.#e.store.subscribe("activeView",e)),this.own(this.#e.store.subscribe("runtimeEnabled",e)),this.own(this.#e.store.subscribe("logLevel",e)),this.own(this.#e.store.subscribe("parsers",e)),this.own(this.#e.store.subscribe("files",e)),this.own(this.#e.store.subscribe("outDirectory",e)),this.own(this.#e.i18n.subscribe(()=>this.#n())),this.#n()}async#a(){if(!this.#s){this.#s=!0,this.#n();try{await Se(this.#e)}finally{this.#s=!1,this.#n()}}}async#i(e){if(!this.#s){this.#s=!0,this.#n();try{const t=await this.#e.api.setLogLevel(e,this.#t,this.#e.signal);this.#e.store.setLogLevel(t),this.#e.toast.show(this.#e.i18n.t("toast.logLevelUpdated",{local:t.local,docker:t.docker}),"ok")}catch(t){this.#e.toast.show(this.#e.i18n.t("toast.logLevelError",{message:ee(t)}),"error")}finally{this.#s=!1,this.#n()}}}#n(){const{store:e,i18n:t}=this.#e,s=e.get("runtimeEnabled"),i=e.get("logLevel"),a=e.get("parsers"),o=e.get("files"),l=e.get("outDirectory"),c=this.#t==="docker"?i.docker.toLowerCase():i.local.toLowerCase(),d=et.map(({scope:m,labelKey:y})=>{const w=this.#t===m;return`
        <button
          type="button"
          class="segmented__btn${w?" is-active":""}"
          data-action="set-scope"
          data-scope="${b(m)}"
          aria-pressed="${w?"true":"false"}"
        >${n(t.t(y))}</button>
      `}).join(""),u=Ze.map(m=>{const y=c===m.level;return`
        <button
          type="button"
          class="level-card tile tile--interactive${y?" is-active":""}"
          data-action="set-level"
          data-level="${b(m.level)}"
          ${this.#s?"disabled":""}
        >
          <div class="level-card__head">
            <span class="level-card__name">${n(t.t(m.titleKey))}</span>
            ${y?`<span class="badge badge--ok">${n(t.t("pipeline.legendOk"))}</span>`:`<span class="badge badge--neutral">${n(m.level)}</span>`}
          </div>
          <p class="level-card__desc">${n(t.t(m.descKey))}</p>
        </button>
      `}).join(""),p=a.length===0?'<p class="text-muted">—</p>':`
          <div class="parser-list">
            ${a.map(m=>`
                  <article class="parser-card tile">
                    <div class="parser-card__head">
                      <span class="parser-card__name">${n(m.format_id)}</span>
                      <span class="badge badge--info">LogLineParser</span>
                    </div>
                    <p class="parser-card__desc">${n(m.description)}</p>
                  </article>
                `).join("")}
          </div>
        `,v=o.length===0?`
          <div class="empty-state">
            <span class="empty-state__icon">${g("i-folder","icon--md")}</span>
            <p class="empty-state__text">${n(t.t("settings.filesEmpty"))}</p>
          </div>
        `:`
          <div class="files-table-wrap">
            <table class="files-table">
              <thead>
                <tr>
                  <th>${n(t.t("settings.filePath"))}</th>
                  <th>${n(t.t("settings.fileCategory"))}</th>
                  <th>${n(t.t("settings.fileService"))}</th>
                  <th>${n(t.t("settings.fileLines"))}</th>
                  <th>${n(t.t("settings.fileSize"))}</th>
                  <th>${n(t.t("traces.updatedAt"))}</th>
                  <th>${n(t.t("settings.fileAction"))}</th>
                </tr>
              </thead>
              <tbody>
                ${o.map(m=>`
                      <tr data-action="open-file" data-file-path="${b(m.relative_path)}">
                        <td class="file-path">${n(m.relative_path)}</td>
                        <td><span class="badge badge--info">${n(m.category)}</span></td>
                        <td class="text-mono">${n(m.service)}</td>
                        <td class="text-mono">${m.line_count}</td>
                        <td class="text-mono">${n(Ce(m.size_bytes))}</td>
                        <td class="text-mono">${n(K(m.modified_at))}</td>
                        <td>
                          <button
                            type="button"
                            class="btn btn--sm btn--ghost"
                            data-action="open-file"
                            data-file-path="${b(m.relative_path)}"
                          >
                            <span>${n(t.t("settings.openFile"))}</span>
                            ${g("i-arrow-right","icon--sm")}
                          </button>
                        </td>
                      </tr>
                    `).join("")}
              </tbody>
            </table>
          </div>
        `;this.root.innerHTML=`
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${n(t.t("settings.title"))}</h1>
          <p class="view-header__subtitle">${n(t.t("settings.subtitle"))}</p>
        </div>
        <div class="view-header__actions">
          <button type="button" class="btn btn--sm" data-action="refresh-all">
            ${g("i-refresh","icon--sm")}
            <span>${n(t.t("topbar.refresh"))}</span>
          </button>
        </div>
      </header>

      <div class="settings-grid">
        <div class="settings-stack">
          <section class="panel">
            <div class="panel__head">
              <div class="panel__head-copy">
                <span class="panel__eyebrow">${n(t.t("nav.settings"))}</span>
                <h2 class="panel__title">${n(t.t("settings.captureTitle"))}</h2>
              </div>
              <span class="badge ${s?"badge--live":"badge--warn"}">
                ${n(t.t(s?"settings.captureEnabled":"settings.captureDisabled"))}
              </span>
            </div>
            <div class="panel__body">
              <div class="runtime-control">
                <div class="runtime-control__copy">
                  <span class="runtime-control__title">${n(t.t(s?"settings.captureEnabled":"settings.captureDisabled"))}</span>
                  <p class="runtime-control__desc">${n(t.t("settings.captureDesc"))}</p>
                </div>
                <button
                  type="button"
                  class="btn ${s?"btn--danger":"btn--primary"}"
                  data-action="toggle-runtime"
                  ${this.#s?"disabled":""}
                >
                  ${g("i-power","icon--sm")}
                  <span>${n(t.t(s?"terminal.pause":"terminal.resume"))}</span>
                </button>
              </div>
            </div>
          </section>

          <section class="panel">
            <div class="panel__head">
              <div class="panel__head-copy">
                <span class="panel__eyebrow">${n(t.t("overview.kpiLogLevel"))}</span>
                <h2 class="panel__title">${n(t.t("settings.logLevelTitle"))}</h2>
                <p class="panel__subtitle">${n(t.t("settings.logLevelDesc"))}</p>
              </div>
              <div class="segmented" role="group">${d}</div>
            </div>
            <div class="panel__body">
              <div class="level-cards">${u}</div>
            </div>
            <div class="panel__foot">
              <span class="text-mono">${n(t.t("settings.localLevel"))}: <strong>${n(i.local)}</strong> (${n(t.t("settings.sourceLabel",{source:i.local_source}))})</span>
              <span class="text-mono">${n(t.t("settings.dockerLevel"))}: <strong>${n(i.docker)}</strong> (${n(t.t("settings.sourceLabel",{source:i.docker_source}))})</span>
            </div>
          </section>
        </div>

        <section class="panel">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${n(t.t("drawer.fieldFormat"))}</span>
              <h2 class="panel__title">${n(t.t("settings.parsersTitle"))}</h2>
              <p class="panel__subtitle">${n(t.t("settings.parsersDesc"))}</p>
            </div>
            <span class="badge badge--info">${a.length}</span>
          </div>
          <div class="panel__body">${p}</div>
        </section>
      </div>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${n(l)}</span>
            <h2 class="panel__title">${n(t.t("settings.filesTitle"))}</h2>
            <p class="panel__subtitle">${n(t.t("settings.filesDesc"))}</p>
          </div>
          <span class="badge badge--neutral">${n(t.t("overview.filesCount",{count:o.length}))}</span>
        </div>
        <div class="panel__body panel__body--flush">${v}</div>
      </section>
    `}}function at(r){const e=JSON.stringify(r,null,2);return n(e).replace(/(&quot;(\\u[a-zA-Z0-9]{4}|\\[^u]|[^\\&])*&quot;(\s*:)?|\b(true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?)/g,s=>s.startsWith("&quot;")?s.endsWith(":")?`<span class="json-key">${s}</span>`:`<span class="json-str">${s}</span>`:s==="true"||s==="false"?`<span class="json-bool">${s}</span>`:s==="null"?`<span class="json-null">${s}</span>`:`<span class="json-num">${s}</span>`)}class nt extends k{#e;#t;#s=null;#a=null;#i=null;#n=null;constructor(e,t,s){super(e),this.#t=t,this.#e=s}onMount(){this.#s=h("#inspector-title",this.root),this.#a=h(".eyebrow",this.root),this.#i=h("#inspector-close",this.root),this.#n=h("#inspector-body",this.root),this.#i!==null&&this.on(this.#i,"click",()=>{this.#e.store.closeInspector()}),this.#t!==null&&this.on(this.#t,"click",()=>{this.#e.store.closeInspector()}),this.on(document,"keydown",e=>{e.key==="Escape"&&this.#e.store.get("drawerOpen")&&this.#e.store.closeInspector()}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null)return;const i=this.#e.store.getSelectedLog();if(i===null)return;switch(s.dataset.action){case"copy-json":this.#r(i);break;case"filter-trace":i.request_id!==null&&(this.#e.store.openTraceInTerminal(i.request_id),this.#e.store.closeInspector());break;case"open-waterfall":i.request_id!==null&&(this.#e.store.openTrace(i.request_id),this.#e.store.closeInspector());break;case"filter-service":this.#e.store.openServiceInTerminal(i.service),this.#e.store.closeInspector();break;case"filter-file":this.#e.store.openFileInTerminal(i.file_path),this.#e.store.closeInspector();break;case"toggle-bookmark":this.#e.store.toggleBookmark(i.id);break}}),this.own(this.#e.store.subscribe("drawerOpen",()=>this.#c())),this.own(this.#e.store.subscribe("selectedLogId",()=>this.#c())),this.own(this.#e.store.subscribe("bookmarks",()=>this.#c())),this.own(this.#e.i18n.subscribe(()=>this.#c())),this.#c()}async#r(e){const t=JSON.stringify(e,null,2);try{await navigator.clipboard.writeText(t),this.#e.toast.show(this.#e.i18n.t("toast.copiedJson"),"ok")}catch{this.#e.toast.show(this.#e.i18n.t("toast.copyFailed"),"error")}}#c(){const{store:e,i18n:t}=this.#e,s=e.get("drawerOpen"),i=e.getSelectedLog(),a=s&&i!==null;if(this.root.classList.toggle("is-open",a),this.root.setAttribute("aria-hidden",a?"false":"true"),this.#t!==null&&(this.#t.classList.toggle("is-open",a),this.#t.setAttribute("aria-hidden",a?"false":"true")),this.#a!==null&&(this.#a.textContent=t.t("drawer.title")),this.#i!==null){const v=t.t("drawer.close");this.#i.setAttribute("aria-label",v),this.#i.setAttribute("title",v)}if(!a||i===null){this.#s!==null&&(this.#s.textContent=t.t("drawer.title"));return}if(this.#s!==null&&(this.#s.textContent=`#${i.id} · ${i.service}`),this.#n===null)return;const o=x.severityCssModifier(i.level),l=e.get("bookmarks").has(i.id),c=Object.entries(i.fields),d=[[t.t("drawer.fieldTimestamp"),i.timestamp],[t.t("drawer.fieldLevel"),i.level.toUpperCase()],[t.t("drawer.fieldCategory"),i.category],[t.t("drawer.fieldService"),i.service],[t.t("drawer.fieldNode"),i.node||"—"],[t.t("drawer.fieldTarget"),i.target||"—"],[t.t("drawer.fieldRequestId"),i.request_id??"—"],[t.t("drawer.fieldSpan"),i.span??"—"],[t.t("drawer.fieldDuration"),i.duration_ms!==null?`${Math.round(i.duration_ms)} ms`:"—"],[t.t("drawer.fieldDecision"),i.decision??"—"],[t.t("drawer.fieldOutcome"),i.outcome??"—"],[t.t("drawer.fieldFile"),`${i.file_path}:${i.line_number}`],[t.t("drawer.fieldFormat"),i.format_id]],u=c.length===0?`<p class="text-muted">${n(t.t("drawer.noFields"))}</p>`:`
          <div class="drawer__meta-grid">
            ${c.map(([v,m])=>`
                  <div class="drawer__meta-cell">
                    <span class="drawer__meta-key">${n(v)}</span>
                    <span class="drawer__meta-val">${n(m)}</span>
                  </div>
                `).join("")}
          </div>
        `,p=i.request_id!==null?`
          <button type="button" class="btn btn--sm btn--primary" data-action="open-waterfall">
            ${g("i-activity","icon--sm")}
            <span>${n(t.t("overview.inspectTrace"))}</span>
          </button>
          <button type="button" class="btn btn--sm" data-action="filter-trace">
            ${g("i-terminal","icon--sm")}
            <span>${n(t.t("drawer.filterByTrace"))}</span>
          </button>
        `:"";this.#n.innerHTML=`
      <div class="drawer__meta-cell">
        <div class="flex-row flex-wrap gap-2">
          <span class="log-row__level log-row__level--${o}">${n(i.level.toUpperCase())}</span>
          <span class="badge badge--neutral">${n(i.service)}</span>
          ${i.simulated?`<span class="badge badge--gold">${n(t.t("terminal.simulatedBadge"))}</span>`:""}
        </div>
        <div class="log-row__msg">${n(i.message)}</div>
      </div>

      <div class="drawer__actions">
        <button type="button" class="btn btn--sm" data-action="copy-json">
          ${g("i-copy","icon--sm")}
          <span>${n(t.t("drawer.copyJson"))}</span>
        </button>
        ${p}
        <button type="button" class="btn btn--sm" data-action="filter-service">
          <span>${n(t.t("drawer.filterByService"))}</span>
        </button>
        <button type="button" class="btn btn--sm" data-action="filter-file">
          <span>${n(t.t("drawer.filterByFile"))}</span>
        </button>
        <button
          type="button"
          class="btn btn--sm${l?" is-active":""}"
          data-action="toggle-bookmark"
          aria-pressed="${l?"true":"false"}"
        >
          ${g("i-star","icon--sm")}
          <span>${n(t.t(l?"drawer.bookmarked":"drawer.bookmark"))}</span>
        </button>
      </div>

      <section>
        <h3 class="panel__eyebrow">${n(t.t("drawer.metadata"))}</h3>
        <div class="drawer__meta-grid">
          ${d.map(([v,m])=>`
                <div class="drawer__meta-cell">
                  <span class="drawer__meta-key">${n(v)}</span>
                  <span class="drawer__meta-val" title="${b(m)}">${n(m)}</span>
                </div>
              `).join("")}
        </div>
      </section>

      <section>
        <h3 class="panel__eyebrow">${n(t.t("drawer.fields"))}</h3>
        ${u}
      </section>

      <section>
        <h3 class="panel__eyebrow">${n(t.t("drawer.rawJson"))}</h3>
        <pre class="json-pre">${at(i)}</pre>
      </section>
    `}}const Le=["services","docker","android","xtask","stand","tests","reports"],rt=["TRACE","DEBUG","INFO","WARN","ERROR"],he=500;function ot(r){switch(r){case"all":return"category.all";case"services":return"category.services";case"docker":return"category.docker";case"android":return"category.android";case"xtask":return"category.xtask";case"stand":return"category.stand";case"tests":return"category.tests";case"reports":return"category.reports"}}function lt(r){return r==="jsonl"||r==="json"||r==="csv"||r==="log"}function ct(r){return r==="all"||Le.includes(r)}function dt(r){return r==="ALL"||rt.includes(r)}class me extends k{#e;#t;#s;#a=null;#i="";#n=null;#r=null;#c=null;#o=null;#l=null;#p=null;#d=null;#u=null;#h=null;#g=null;#f=null;#b=null;#m=null;constructor(e,t,s,i){super(e),this.#e=t,this.#t=s,this.#s=i}setBinding(e,t){const s=this.#t!==e;this.#t=e,this.#s=t,this.root.classList.toggle("is-focused",t),s&&(this.#a=null,this.#v(!0))}onMount(){this.root.className=`terminal-pane${this.#s?" is-focused":""}`,this.on(this.root,"input",e=>{const t=e.target;t instanceof HTMLInputElement&&t.dataset.role==="search-input"&&(this.#e.store.updateTab(this.#t,{search:t.value}),this.#_())}),this.on(this.root,"change",e=>{const t=e.target;if(!(t instanceof HTMLSelectElement))return;const s=t.dataset.role;if(s==="category-select"&&ct(t.value))this.#e.store.updateTab(this.#t,{category:t.value});else if(s==="service-select")this.#e.store.updateTab(this.#t,{service:t.value});else if(s==="level-select"&&dt(t.value))this.#e.store.updateTab(this.#t,{level:t.value});else if(s==="export-select"){const i=t.value;t.value="",lt(i)&&this.#k(i)}}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null)return;const i=s.dataset.action,a=this.#w();if(a!==null)switch(i){case"toggle-pause":{const o=!a.paused;o?this.#a=this.#e.store.get("entries"):this.#a=null,this.#e.store.updateTab(this.#t,{paused:o});break}case"toggle-autoscroll":this.#e.store.updateTab(this.#t,{autoScroll:!a.autoScroll});break;case"toggle-bookmarks":this.#e.store.updateTab(this.#t,{bookmarksOnly:!a.bookmarksOnly});break;case"clear-req":this.#e.store.updateTab(this.#t,{requestId:""});break;case"clear-file":this.#e.store.updateTab(this.#t,{file:""});break;case"reset-filters":this.#e.store.updateTab(this.#t,{category:"all",service:"",level:"ALL",search:"",requestId:"",file:"",bookmarksOnly:!1});break;case"toggle-bookmark":{e.stopPropagation();const o=s.dataset.logId,l=o!==void 0?Number(o):Number.NaN;Number.isFinite(l)&&this.#e.store.toggleBookmark(l);break}case"open-trace":{e.stopPropagation();const o=s.dataset.requestId;o!==void 0&&o.length>0&&this.#e.store.openTrace(o);break}case"inspect-log":{const o=s.dataset.logId,l=o!==void 0?Number(o):Number.NaN;Number.isFinite(l)&&this.#e.store.openLogInspector(l);break}}}),this.own(this.#e.store.subscribe("entries",()=>{this.#e.store.get("activeView")==="terminal"&&this.#_()})),this.own(this.#e.store.subscribe("tabs",()=>{this.#e.store.get("activeView")==="terminal"&&this.#v(!1)})),this.own(this.#e.store.subscribe("bookmarks",()=>{this.#e.store.get("activeView")==="terminal"&&this.#_()})),this.own(this.#e.store.subscribe("selectedLogId",()=>{this.#e.store.get("activeView")==="terminal"&&this.#_()})),this.own(this.#e.store.subscribe("services",()=>{this.#T()})),this.own(this.#e.store.subscribe("activeView",e=>{e==="terminal"&&this.#v(!1)})),this.own(this.#e.i18n.subscribe(()=>{this.#$(),this.#v(!0)})),this.#$(),this.#v(!0)}#w(){return this.#e.store.getTab(this.#t)}#$(){const{i18n:e}=this.#e,t=[`<option value="all">${n(e.t("terminal.allCategories"))}</option>`,...Le.map(i=>`<option value="${b(i)}">${n(e.t(ot(i)))}</option>`)].join(""),s=[`<option value="ALL">${n(e.t("terminal.allLevels"))}</option>`,'<option value="ERROR">ERROR</option>','<option value="WARN">WARN+</option>','<option value="INFO">INFO+</option>','<option value="DEBUG">DEBUG+</option>','<option value="TRACE">TRACE+</option>'].join("");this.root.innerHTML=`
      <div class="terminal-pane__head">
        <div class="terminal-pane__title">
          ${g("i-terminal","icon--sm")}
          <span data-role="pane-title"></span>
          <span class="badge badge--neutral" data-role="pane-count"></span>
          <span class="badge badge--warn is-hidden" data-role="pane-buffered"></span>
        </div>

        <div class="flex-row flex-wrap gap-2">
          <button type="button" class="btn btn--sm" data-action="toggle-pause" data-role="btn-pause"></button>
          <button type="button" class="btn btn--sm" data-action="toggle-autoscroll" data-role="btn-autoscroll">
            <span>${n(e.t("terminal.autoScroll"))}</span>
          </button>
          <button type="button" class="btn btn--sm" data-action="toggle-bookmarks" data-role="btn-bookmarks">
            ${g("i-star","icon--sm")}
            <span>${n(e.t("terminal.bookmarksOnly"))}</span>
          </button>
          <select class="filter-select" data-role="export-select" aria-label="${b(e.t("terminal.export"))}">
            <option value="">${n(e.t("terminal.export"))}…</option>
            <option value="jsonl">${n(e.t("terminal.exportJsonl"))}</option>
            <option value="json">${n(e.t("terminal.exportJson"))}</option>
            <option value="csv">${n(e.t("terminal.exportCsv"))}</option>
            <option value="log">${n(e.t("terminal.exportLog"))}</option>
          </select>
        </div>
      </div>

      <div class="terminal-filters">
        <select class="filter-select" data-role="category-select" aria-label="${b(e.t("terminal.allCategories"))}">
          ${t}
        </select>

        <select class="filter-select" data-role="service-select" aria-label="${b(e.t("terminal.allServices"))}"></select>

        <select class="filter-select" data-role="level-select" aria-label="${b(e.t("terminal.allLevels"))}">
          ${s}
        </select>

        <div class="filter-search-wrap">
          <span class="filter-search-wrap__icon">${g("i-search","icon--sm")}</span>
          <input
            type="search"
            class="filter-search"
            data-role="search-input"
            placeholder="${b(e.t("terminal.searchPlaceholder"))}"
            autocomplete="off"
            spellcheck="false"
          />
        </div>

        <div class="flex-row flex-wrap gap-2" data-role="active-chips"></div>
      </div>

      <div class="log-stream" data-role="log-stream" role="list"></div>
    `,this.#n=h("[data-role='pane-title']",this.root),this.#r=h("[data-role='pane-count']",this.root),this.#c=h("[data-role='pane-buffered']",this.root),this.#o=h("[data-role='category-select']",this.root),this.#l=h("[data-role='service-select']",this.root),this.#p=h("[data-role='level-select']",this.root),this.#d=h("[data-role='search-input']",this.root),this.#u=h("[data-role='active-chips']",this.root),this.#h=h("[data-role='btn-pause']",this.root),this.#g=h("[data-role='btn-autoscroll']",this.root),this.#f=h("[data-role='btn-bookmarks']",this.root),this.#b=h("[data-role='export-select']",this.root),this.#m=h("[data-role='log-stream']",this.root),this.#i="",this.#T()}#T(){if(this.#l===null)return;const e=new Set;for(const o of L)e.add(o.filterService);for(const o of this.#e.store.get("services"))o.service.trim().length>0&&e.add(o.service.trim());const t=this.#w();t!==null&&t.service.trim().length>0&&e.add(t.service.trim());const s=Array.from(e).sort((o,l)=>o.localeCompare(l)),i=`${this.#e.i18n.locale}:${s.join("|")}`;if(i===this.#i)return;this.#i=i;const a=t?.service??"";this.#l.innerHTML=[`<option value="">${n(this.#e.i18n.t("terminal.allServices"))}</option>`,...s.map(o=>`<option value="${b(o)}">${n(o)}</option>`)].join(""),this.#l.value=a}#v(e){const t=this.#w();t!==null&&(t.paused||(this.#a=null),this.#T(),this.#y(t,e),this.#_())}#y(e,t){const{i18n:s}=this.#e;if(this.#n!==null&&(this.#n.textContent=e.title),this.#c!==null&&(e.paused&&e.bufferedCount>0?(this.#c.textContent=s.t("terminal.bufferedNotice",{count:e.bufferedCount}),this.#c.classList.remove("is-hidden")):this.#c.classList.add("is-hidden")),this.#o!==null&&this.#o.value!==e.category&&(this.#o.value=e.category),this.#l!==null&&this.#l.value!==e.service&&(this.#l.value=e.service),this.#p!==null&&this.#p.value!==e.level&&(this.#p.value=e.level),this.#d!==null&&(t||document.activeElement!==this.#d)&&(this.#d.value=e.search),this.#h!==null&&(this.#h.classList.toggle("is-active",e.paused),this.#h.innerHTML=`${g(e.paused?"i-play":"i-pause","icon--sm")}<span>${n(s.t(e.paused?"terminal.resume":"terminal.pause"))}</span>`),this.#g!==null&&this.#g.classList.toggle("is-active",e.autoScroll),this.#f!==null&&this.#f.classList.toggle("is-active",e.bookmarksOnly),this.#b!==null&&this.#b.value!==""&&(this.#b.value=""),this.#u!==null){const i=[];e.requestId.trim().length>0&&i.push(`
          <button type="button" class="btn btn--sm is-active" data-action="clear-req">
            <span>req: ${n(e.requestId)}</span>
            ${g("i-x","icon--sm")}
          </button>
        `),e.file.trim().length>0&&i.push(`
          <button type="button" class="btn btn--sm is-active" data-action="clear-file">
            <span>${n(s.t("terminal.fileFilterActive",{file:e.file}))}</span>
            ${g("i-x","icon--sm")}
          </button>
        `),(e.category!=="all"||e.service.length>0||e.level!=="ALL"||e.search.length>0||e.requestId.length>0||e.file.length>0||e.bookmarksOnly)&&i.push(`
          <button type="button" class="btn btn--sm btn--ghost" data-action="reset-filters">
            <span>${n(s.t("terminal.clearFilters"))}</span>
          </button>
        `),this.#u.innerHTML=i.join("")}}#_(){const e=this.#w();if(e===null||this.#m===null)return;const{store:t,i18n:s}=this.#e,i=e.paused&&this.#a!==null?this.#a:t.get("entries"),a=t.get("bookmarks"),o=t.get("selectedLogId"),l=x.filter(i,e,a),c=l.length>he?l.slice(l.length-he):l;if(this.#r!==null&&(this.#r.textContent=s.t("terminal.showingCount",{shown:c.length,total:i.length})),c.length===0){this.#m.innerHTML=`
        <div class="empty-state">
          <span class="empty-state__icon">${g("i-terminal","icon--md")}</span>
          <p class="empty-state__title">${n(s.t("terminal.emptyTitle"))}</p>
          <p class="empty-state__text">${n(s.t("terminal.emptyHint"))}</p>
        </div>
      `;return}const d=c.map(u=>$e(u,{selected:u.id===o,bookmarked:a.has(u.id),i18n:s,searchHighlight:e.search})).join("");this.#m.innerHTML=d,e.autoScroll&&!e.paused&&(this.#m.scrollTop=this.#m.scrollHeight)}#k(e){const t=this.#w();if(t===null)return;const s=this.#e.api.buildExportUrl(e,t),i=document.createElement("a");i.href=s,i.download=`facepay-logs.${e}`,i.rel="noopener noreferrer",document.body.appendChild(i),i.click(),i.remove()}}class ut extends k{#e;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null)return;switch(s.dataset.action){case"activate-tab":{const a=s.dataset.tabId;a!==void 0&&this.#e.store.activateTab(a);break}case"close-tab":{e.stopPropagation();const a=s.dataset.tabId;a!==void 0&&this.#e.store.closeTab(a);break}case"add-tab":{const a=this.#e.store.get("tabs").length+1;this.#e.store.addTab({title:this.#e.i18n.t("terminal.defaultTabTitle",{num:a})});break}case"toggle-split":this.#e.store.toggleSplitView();break}}),this.own(this.#e.store.subscribe("tabs",()=>this.#t())),this.own(this.#e.store.subscribe("activeTabId",()=>this.#t())),this.own(this.#e.store.subscribe("secondaryTabId",()=>this.#t())),this.own(this.#e.store.subscribe("splitView",()=>this.#t())),this.own(this.#e.i18n.subscribe(()=>this.#t())),this.#t()}#t(){const{store:e,i18n:t}=this.#e,s=e.get("tabs"),i=e.get("activeTabId"),a=e.get("secondaryTabId"),o=e.get("splitView"),l=s.length>1,c=s.map(u=>{const p=u.id===i,v=o&&u.id===a,m=p?" is-active":"",y=u.service.length>0?`${u.title} · ${u.service}`:u.requestId.length>0?`${u.title} · ${u.requestId.slice(0,10)}`:u.title,w=u.bufferedCount>0?`<span class="tab-btn__count" title="${b(t.t("terminal.bufferedNotice",{count:u.bufferedCount}))}">+${u.bufferedCount}</span>`:v?'<span class="tab-btn__count">2</span>':"",f=l?`<span class="tab-btn__close" role="button" tabindex="0" data-action="close-tab" data-tab-id="${b(u.id)}" aria-label="${b(t.t("terminal.closeTab"))}">${g("i-x","icon--sm")}</span>`:"";return`
          <button
            type="button"
            class="tab-btn${m}"
            data-action="activate-tab"
            data-tab-id="${b(u.id)}"
            aria-selected="${p?"true":"false"}"
          >
            <span>${n(y)}</span>
            ${w}
            ${f}
          </button>
        `}).join(""),d=o?t.t("terminal.singleView"):t.t("terminal.splitView");this.root.innerHTML=`
      <div class="tab-strip" role="tablist">
        ${c}
        <button
          type="button"
          class="btn btn--sm btn--ghost"
          data-action="add-tab"
          title="${b(t.t("terminal.newTab"))}"
        >
          ${g("i-plus","icon--sm")}
          <span>${n(t.t("terminal.newTab"))}</span>
        </button>
      </div>

      <div class="terminal-tabs__actions">
        <button
          type="button"
          class="btn btn--sm${o?" is-active":""}"
          data-action="toggle-split"
          aria-pressed="${o?"true":"false"}"
        >
          ${g("i-columns","icon--sm")}
          <span>${n(d)}</span>
        </button>
      </div>
    `}}class pt extends k{#e;#t=null;#s=null;#a=null;#i=null;constructor(e,t){super(e),this.#e=t}onMount(){this.root.innerHTML=`
      <div class="terminal-layout">
        <div class="terminal-tabs" data-role="tab-bar"></div>
        <div class="terminal-panes" data-role="panes"></div>
      </div>
    `;const e=h("[data-role='tab-bar']",this.root);this.#s=h("[data-role='panes']",this.root),e!==null&&(this.#t=new ut(e,this.#e).mount()),this.own(this.#e.store.subscribe("activeTabId",()=>this.#n())),this.own(this.#e.store.subscribe("secondaryTabId",()=>this.#n())),this.own(this.#e.store.subscribe("splitView",()=>this.#n())),this.own(this.#e.store.subscribe("tabs",()=>this.#n())),this.#n()}onDestroy(){this.#a?.destroy(),this.#a=null,this.#i?.destroy(),this.#i=null,this.#t?.destroy(),this.#t=null}#n(){if(this.#s===null)return;const e=this.#e.store.getActiveTab(),t=this.#e.store.get("splitView"),s=t?this.#e.store.getSecondaryTab():null,i=t&&s!==null&&s.id!==e.id;if(this.#s.classList.toggle("is-split",i),this.#a===null){const a=document.createElement("div");this.#s.appendChild(a),this.#a=new me(a,this.#e,e.id,!0).mount()}else this.#a.setBinding(e.id,!0);if(i&&s!==null)if(this.#i===null){const a=document.createElement("div");this.#s.appendChild(a),this.#i=new me(a,this.#e,s.id,!1).mount()}else this.#i.setBinding(s.id,!1);else this.#i!==null&&(this.#i.root.remove(),this.#i.destroy(),this.#i=null)}}function ht(r){const e=r.trim().toLowerCase();return e.includes("error")||e.includes("fail")||e.includes("spoof")||e.includes("decline")||e.includes("reject")||e.includes("blocked")?"error":e.includes("warn")||e.includes("ambiguous")?"warn":"ok"}function mt(r,e,t){if(e!==void 0){const a=t.find(o=>o.from===e.node&&o.to===r.node||o.from===e.service&&o.to===r.service);if(a!==void 0&&a.protocol.trim().length>0)return a.protocol}const s=t.find(a=>a.to===r.node||a.to===r.service);if(s!==void 0&&s.protocol.trim().length>0)return s.protocol;const i=`${r.node} ${r.service}`.toLowerCase();return i.includes("gateway")||i.includes("android")?"HTTPS mTLS":i.includes("qdrant")||i.includes("postgres")||i.includes("storage")?"Qdrant / SQL":"NATS JetStream"}function ve(r){const e=Date.parse(r);return Number.isFinite(e)?e:null}class vt{static render(e,t){if(e.hops.length===0)return`<p class="text-muted">${n(t.t("pipeline.noHops"))}</p>`;const s=ve(e.started_at),i=e.hops.map(d=>d.duration_ms!==null&&Number.isFinite(d.duration_ms)&&d.duration_ms>0?d.duration_ms:12),a=i.reduce((d,u)=>d+u,0),o=Math.max(e.total_duration_ms,a,1);let l=0;return`<div class="waterfall">${e.hops.map((d,u)=>{const p=u>0?e.hops[u-1]:void 0,v=i[u]??12;let m=l;const y=ve(d.started_at);if(s!==null&&y!==null&&y>=s){const P=y-s;P<=o&&(m=P)}l=Math.max(l+v,m+v);const w=Math.max(0,Math.min(92,m/o*100)),f=v/o*100,_=Math.max(4,Math.min(100-w,f)),E=ht(d.status),S=mt(d,p,e.edges),M=d.duration_ms!==null&&Number.isFinite(d.duration_ms)?`${Math.round(d.duration_ms)} ms`:`~${Math.round(v)} ms`,N=`+${Math.round(m)} ms`;return`
        <div
          class="wf-item"
          data-action="filter-hop-service"
          data-service="${b(d.service)}"
          role="button"
          tabindex="0"
        >
          <div class="wf-item__head">
            <div class="wf-item__left">
              <span class="badge badge--neutral">#${u+1}</span>
              <span class="wf-item__service">${n(d.service)}</span>
              <span class="badge badge--${E}">${n(d.operation)}</span>
              <span class="wf-item__msg">${n(d.summary)}</span>
            </div>
            <div class="wf-item__right">
              <span class="wf-protocol">${n(S)}</span>
              <span class="text-mono text-muted">${n(N)}</span>
              <span class="wf-duration">${n(M)}</span>
            </div>
          </div>
          <div class="wf-track" aria-label="${b(`${d.service} ${M}`)}">
            <div
              class="wf-bar wf-bar--${E}"
              style="left: ${w.toFixed(2)}%; width: ${_.toFixed(2)}%;"
            ></div>
          </div>
        </div>
      `}).join("")}</div>`}}class gt extends k{#e;#t="";#s=new Map;#a=null;#i=null;#n=null;#r=null;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"input",e=>{const t=e.target;t instanceof HTMLInputElement&&t.dataset.role==="trace-search"&&(this.#t=t.value,this.#o())}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null)return;switch(s.dataset.action){case"select-trace":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&(this.#e.store.set("selectedTraceId",a),this.#d(a));break}case"open-trace-logs":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&this.#e.store.openTraceInTerminal(a);break}case"replay-pipeline":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&(this.#e.store.setActiveView("pipeline"),this.#e.bus.emit("pipeline:animate",{requestId:a}));break}case"export-trace":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&this.#u(a);break}case"filter-hop-service":{const a=s.dataset.service;a!==void 0&&a.length>0&&this.#e.store.openServiceInTerminal(a);break}case"toggle-bookmark":{e.stopPropagation();const a=s.dataset.logId,o=a!==void 0?Number(a):Number.NaN;Number.isFinite(o)&&this.#e.store.toggleBookmark(o);break}case"open-trace":{e.stopPropagation();const a=s.dataset.requestId;a!==void 0&&a.length>0&&this.#e.store.set("selectedTraceId",a);break}case"inspect-log":{const a=s.dataset.logId,o=a!==void 0?Number(a):Number.NaN;Number.isFinite(o)&&this.#e.store.openLogInspector(o);break}}}),this.own(this.#e.store.subscribe("traces",()=>{this.#e.store.get("activeView")==="traces"&&(this.#o(),this.#l())})),this.own(this.#e.store.subscribe("selectedTraceId",e=>{this.#e.store.get("activeView")==="traces"&&(this.#o(),this.#l(),e!==null&&this.#d(e))})),this.own(this.#e.store.subscribe("entries",()=>{this.#e.store.get("activeView")==="traces"&&this.#l()})),this.own(this.#e.store.subscribe("bookmarks",()=>{this.#e.store.get("activeView")==="traces"&&this.#l()})),this.own(this.#e.store.subscribe("activeView",e=>{if(e==="traces"){this.#o(),this.#l();const t=this.#e.store.get("selectedTraceId");t!==null&&this.#d(t)}})),this.own(this.#e.i18n.subscribe(()=>{this.#c(),this.#o(),this.#l()})),this.#c(),this.#o(),this.#l()}#c(){const{i18n:e}=this.#e;this.root.innerHTML=`
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${n(e.t("traces.title"))}</h1>
          <p class="view-header__subtitle">${n(e.t("traces.subtitle"))}</p>
        </div>
      </header>

      <div class="traces-layout">
        <aside class="panel traces-list-panel">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${n(e.t("drawer.fieldRequestId"))}</span>
              <h2 class="panel__title">${n(e.t("traces.listTitle"))}</h2>
            </div>
          </div>
          <div class="traces-list-search">
            <input
              type="search"
              data-role="trace-search"
              placeholder="${b(e.t("terminal.requestIdPlaceholder"))}"
              value="${b(this.#t)}"
              autocomplete="off"
              spellcheck="false"
            />
          </div>
          <div class="traces-list" data-role="traces-list"></div>
        </aside>

        <section class="traces-detail" data-role="traces-detail"></section>
      </div>
    `,this.#i=h("[data-role='traces-list']",this.root),this.#n=h("[data-role='traces-detail']",this.root),this.#r=h("[data-role='trace-search']",this.root),this.#r!==null&&(this.#r.value=this.#t)}#o(){if(this.#i===null)return;const{store:e,i18n:t}=this.#e,s=e.get("traces"),i=e.get("selectedTraceId"),a=this.#t.trim().toLowerCase(),o=a.length===0?s:s.filter(l=>`${l.request_id} ${l.flow_kind} ${l.status} ${l.outcome??""} ${l.current_node}`.toLowerCase().includes(a));if(o.length===0){this.#i.innerHTML=`
        <div class="empty-state">
          <span class="empty-state__icon">${g("i-activity","icon--md")}</span>
          <p class="empty-state__text">${n(t.t("traces.emptyList"))}</p>
        </div>
      `;return}this.#i.innerHTML=o.map(l=>{const c=l.request_id===i,d=J(l.status,l.outcome),u=l.outcome??l.status,p=Array.from(new Set(l.hops.map(v=>v.service))).slice(0,4).map(v=>`<span class="badge badge--neutral">${n(v)}</span>`).join("");return`
          <article
            class="trace-card${c?" is-selected":""}"
            data-action="select-trace"
            data-request-id="${b(l.request_id)}"
            role="button"
            tabindex="0"
          >
            <div class="trace-card__head">
              <span class="trace-card__id">${n(l.request_id)}</span>
              <span class="${d}">${n(u)}</span>
            </div>
            <div class="trace-card__services">
              <span class="badge badge--info">${n(l.flow_kind)}</span>
              ${p}
            </div>
            <div class="trace-card__meta">
              <span>${n(t.t("traces.hopsCount",{count:l.hops.length}))}</span>
              <span>${Math.round(l.total_duration_ms)} ms</span>
            </div>
          </article>
        `}).join("")}#l(){if(this.#n===null)return;const{store:e,i18n:t}=this.#e,s=e.getSelectedTrace();if(s===null){this.#n.innerHTML=`
        <div class="panel">
          <div class="panel__body">
            <div class="empty-state">
              <span class="empty-state__icon">${g("i-activity","icon--md")}</span>
              <p class="empty-state__title">${n(t.t("traces.detailTitle"))}</p>
              <p class="empty-state__text">${n(t.t("traces.selectHint"))}</p>
            </div>
          </div>
        </div>
      `;return}const i=this.#p(s),a=e.get("bookmarks"),o=e.get("selectedLogId"),l=J(s.status,s.outcome),c=i.length===0?`
          <div class="empty-state">
            <p class="empty-state__text">${n(t.t("traces.noRelatedLogs"))}</p>
          </div>
        `:i.map(d=>$e(d,{selected:d.id===o,bookmarked:a.has(d.id),i18n:t})).join("");this.#n.innerHTML=`
      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${n(s.flow_kind.toUpperCase())}</span>
            <h2 class="panel__title">${n(s.request_id)}</h2>
          </div>
          <div class="panel__actions">
            <button
              type="button"
              class="btn btn--sm btn--primary"
              data-action="replay-pipeline"
              data-request-id="${b(s.request_id)}"
            >
              ${g("i-play","icon--sm")}
              <span>${n(t.t("traces.replayInPipeline"))}</span>
            </button>
            <button
              type="button"
              class="btn btn--sm"
              data-action="open-trace-logs"
              data-request-id="${b(s.request_id)}"
            >
              ${g("i-terminal","icon--sm")}
              <span>${n(t.t("traces.openLogs"))}</span>
            </button>
            <button
              type="button"
              class="btn btn--sm"
              data-action="export-trace"
              data-request-id="${b(s.request_id)}"
            >
              ${g("i-download","icon--sm")}
              <span>${n(t.t("terminal.exportJsonl"))}</span>
            </button>
          </div>
        </div>
        <div class="panel__body">
          <div class="trace-summary-grid">
            <div class="trace-summary-cell">
              <span class="trace-summary-cell__label">${n(t.t("traces.outcome"))}</span>
              <span class="trace-summary-cell__value"><span class="${l}">${n(s.outcome??s.status)}</span></span>
            </div>
            <div class="trace-summary-cell">
              <span class="trace-summary-cell__label">${n(t.t("traces.duration"))}</span>
              <span class="trace-summary-cell__value">${Math.round(s.total_duration_ms)} ms</span>
            </div>
            <div class="trace-summary-cell">
              <span class="trace-summary-cell__label">${n(t.t("traces.currentNode"))}</span>
              <span class="trace-summary-cell__value">${n(s.current_node)}</span>
            </div>
            <div class="trace-summary-cell">
              <span class="trace-summary-cell__label">${n(t.t("traces.startedAt"))}</span>
              <span class="trace-summary-cell__value">${n(K(s.started_at))}</span>
            </div>
          </div>
        </div>
      </section>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${n(t.t("traces.detailTitle"))}</span>
            <h2 class="panel__title">${n(t.t("traces.timelineTitle"))}</h2>
          </div>
          <span class="badge badge--info">${n(t.t("traces.hopsCount",{count:s.hops.length}))}</span>
        </div>
        <div class="panel__body">
          ${vt.render(s,t)}
        </div>
      </section>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${n(t.t("traces.relatedLogsTitle"))}</span>
            <h2 class="panel__title">${n(t.t("traces.relatedLogsTitle"))}</h2>
          </div>
          <span class="badge badge--neutral">${i.length}</span>
        </div>
        <div class="panel__body panel__body--flush">
          <div role="list">${c}</div>
        </div>
      </section>
    `}#p(e){const t=this.#e.store.get("entries").filter(s=>s.request_id===e.request_id);return t.length>0?t:this.#s.get(e.request_id)??[]}async#d(e){if(!(this.#e.store.get("entries").some(s=>s.request_id===e)||this.#s.has(e)||this.#a===e)){this.#a=e;try{const s=await this.#e.api.getTraceDetail(e,this.#e.signal);this.#s.set(e,s.entries),this.#e.store.get("selectedTraceId")===e&&this.#l()}catch{}finally{this.#a===e&&(this.#a=null)}}}#u(e){const t={id:"trace-export",title:e,category:"all",service:"",level:"ALL",search:"",requestId:e,file:"",paused:!1,autoScroll:!1,bookmarksOnly:!1,bufferedCount:0},s=this.#e.api.buildExportUrl("jsonl",t),i=document.createElement("a");i.href=s,i.download=`trace-${e}.jsonl`,i.rel="noopener noreferrer",document.body.appendChild(i),i.click(),i.remove()}}function ft(r){const e=String(r.getUTCHours()).padStart(2,"0"),t=String(r.getUTCMinutes()).padStart(2,"0"),s=String(r.getUTCSeconds()).padStart(2,"0");return`${e}:${t}:${s} UTC`}class bt extends k{#e;#t;#s=null;#a=null;#i=null;#n=null;constructor(e,t,s){super(e),this.#e=t,this.#t=s}onMount(){this.#s=h("#status-entries",this.root),this.#a=h("#status-traces",this.root),this.#i=h("#status-outdir",this.root),this.#n=h("#status-clock",this.root),this.own(this.#e.subscribe("entries",()=>this.#r())),this.own(this.#e.subscribe("traces",()=>this.#r())),this.own(this.#e.subscribe("outDirectory",()=>this.#c())),this.own(this.#t.subscribe(()=>this.#r()));const e=setInterval(()=>{this.#o()},1e3);this.own(()=>clearInterval(e)),this.#r(),this.#c(),this.#o()}#r(){const e=this.#e.get("entries").length,t=this.#e.get("traces").length;this.#s!==null&&(this.#s.textContent=`${e} ${this.#t.t("topbar.entries")}`),this.#a!==null&&(this.#a.textContent=`${t} ${this.#t.t("topbar.traces")}`)}#c(){if(this.#i===null)return;const e=this.#e.get("outDirectory").trim(),t=e.length===0?"out/":e.endsWith("/")?e:`${e}/`;this.#i.textContent=t,this.#i.title=t}#o(){this.#n!==null&&(this.#n.textContent=ft(new Date))}}const wt=5,yt=180;function _t(r){switch(r){case"ok":return"i-check-circle";case"warn":case"error":return"i-alert-triangle";case"info":return"i-activity"}}class Tt extends k{#e;#t=new Map;#s=new Map;constructor(e,t){super(e),this.#e=t}onMount(){this.own(this.#e.subscribe(e=>{e.type==="push"?this.#a(e.toast):e.type==="dismiss"?this.#i(e.id):this.#r()})),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action='dismiss-toast']");if(s==null)return;const i=s.dataset.toastId,a=i!==void 0?Number(i):Number.NaN;Number.isFinite(a)&&this.#i(a)})}onDestroy(){this.#r()}#a(e){for(;this.#t.size>=wt;){const s=this.#t.keys().next().value;if(s===void 0)break;this.#n(s)}const t=document.createElement("div");if(t.className=`toast toast--${e.kind}`,t.setAttribute("role",e.kind==="error"?"alert":"status"),t.dataset.toastId=String(e.id),t.innerHTML=`
      ${g(_t(e.kind),"icon--sm")}
      <span>${n(e.message)}</span>
      <button type="button" class="btn btn--ghost btn--icon btn--sm" data-action="dismiss-toast" data-toast-id="${e.id}" aria-label="Dismiss">
        ${g("i-x","icon--sm")}
      </button>
    `,this.root.appendChild(t),this.#t.set(e.id,t),e.durationMs>0){const s=setTimeout(()=>{this.#i(e.id)},e.durationMs);this.#s.set(e.id,s)}}#i(e){const t=this.#s.get(e);t!==void 0&&(clearTimeout(t),this.#s.delete(e));const s=this.#t.get(e);if(s===void 0)return;s.classList.add("is-leaving");const i=setTimeout(()=>{this.#n(e)},yt);this.#s.set(e,i)}#n(e){const t=this.#s.get(e);t!==void 0&&(clearTimeout(t),this.#s.delete(e));const s=this.#t.get(e);s!==void 0&&(s.remove(),this.#t.delete(e))}#r(){for(const e of this.#s.values())clearTimeout(e);this.#s.clear();for(const e of this.#t.values())e.remove();this.#t.clear()}}class $t{#e=new Map;emit(e,t){const s=this.#e.get(e);if(s!==void 0)for(const i of[...s])i(t)}on(e,t){let s=this.#e.get(e);s===void 0&&(s=new Set,this.#e.set(e,s));const i=t;return s.add(i),()=>{s.delete(i),s.size===0&&this.#e.delete(e)}}clear(){this.#e.clear()}}class kt extends Error{status;endpoint;constructor(e,t,s){super(s),this.name="ApiError",this.status=t,this.endpoint=e}}class te{#e;#t;constructor(e="",t){this.#e=e.replace(/\/+$/,""),this.#t=t??((s,i)=>globalThis.fetch(s,i))}getStatus(e){return this.#s("/api/v1/status",{method:"GET"},e)}getLogs(e,t){const s=new URLSearchParams;e!==void 0&&(e.category!==void 0&&e.category!=="all"&&s.set("category",e.category),e.service!==void 0&&e.service.trim().length>0&&s.set("service",e.service.trim()),e.level!==void 0&&e.level!=="ALL"&&s.set("level",e.level),e.requestId!==void 0&&e.requestId.trim().length>0&&s.set("request_id",e.requestId.trim()),e.search!==void 0&&e.search.trim().length>0&&s.set("search",e.search.trim()),e.file!==void 0&&e.file.trim().length>0&&s.set("file",e.file.trim()),e.limit!==void 0&&e.limit>0&&s.set("limit",String(Math.floor(e.limit))),e.afterId!==void 0&&e.afterId>0&&s.set("after_id",String(Math.floor(e.afterId))));const i=s.toString(),a=i.length>0?`/api/v1/logs?${i}`:"/api/v1/logs";return this.#s(a,{method:"GET"},t)}getTraces(e){return this.#s("/api/v1/traces",{method:"GET"},e)}getTraceDetail(e,t){const s=encodeURIComponent(e);return this.#s(`/api/v1/traces/${s}`,{method:"GET"},t)}getFiles(e){return this.#s("/api/v1/files",{method:"GET"},e)}getLogLevel(e){return this.#s("/api/v1/log-level",{method:"GET"},e)}setLogLevel(e,t="both",s){return this.#s("/api/v1/log-level",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({level:e,scope:t})},s)}setRuntimeEnabled(e,t){return this.#s("/api/v1/toggle",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({enabled:e})},t)}simulate(e,t){return this.#s("/api/v1/simulate",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({scenario:e})},t)}clearSimulation(e){return this.#s("/api/v1/simulate/clear",{method:"POST",headers:{"Content-Type":"application/json"}},e)}buildExportUrl(e,t){const s=new URLSearchParams;return s.set("format",e),t.category!=="all"&&s.set("category",t.category),t.service.trim().length>0&&t.service.trim().toLowerCase()!=="all"&&s.set("service",t.service.trim()),t.level!=="ALL"&&s.set("level",t.level),t.requestId.trim().length>0&&s.set("request_id",t.requestId.trim()),t.search.trim().length>0&&s.set("search",t.search.trim()),t.file.trim().length>0&&s.set("file",t.file.trim()),`${this.#e}/api/v1/export?${s.toString()}`}async#s(e,t,s){const i=`${this.#e}${e}`,a=s===void 0?{...t,cache:"no-store"}:{...t,cache:"no-store",signal:s},o=await this.#t(i,a);if(!o.ok){const l=await te.#a(o);throw new kt(e,o.status,l)}return await o.json()}static async#a(e){try{const t=await e.text();if(t.trim().length===0)return`HTTP ${e.status} ${e.statusText}`.trim();try{const s=JSON.parse(t);if(typeof s.error=="string"&&s.error.trim().length>0)return s.error}catch{}return t.slice(0,200)}catch{return`HTTP ${e.status}`}}}class St{#e;#t=new Map;#s=new Set;constructor(e){this.#e={...e}}get snapshot(){return this.#e}get(e){return this.#e[e]}set(e,t){const s=this.#e[e];Object.is(s,t)||(this.#e={...this.#e,[e]:t},this.#a(e,t,s),this.#i())}update(e){const t=[],s={...this.#e};for(const i of Object.keys(e)){if(!Object.prototype.hasOwnProperty.call(e,i))continue;const a=e[i],o=this.#e[i];Object.is(o,a)||(s[i]=a,t.push({key:i,next:a,prev:o}))}if(t.length!==0){this.#e=s;for(const i of t)this.#a(i.key,i.next,i.prev);this.#i()}}subscribe(e,t,s){let i=this.#t.get(e);i===void 0&&(i=new Set,this.#t.set(e,i));const a=t;if(i.add(a),s?.immediate===!0){const o=this.#e[e];t(o,o)}return()=>{i.delete(a),i.size===0&&this.#t.delete(e)}}subscribeAny(e){return this.#s.add(e),()=>{this.#s.delete(e)}}#a(e,t,s){const i=this.#t.get(e);if(i!==void 0)for(const a of[...i])a(t,s)}#i(){for(const e of[...this.#s])e()}}const ge=6e3,Lt={local:"important",docker:"important",local_source:"default",docker_source:"default"},Et={nodes:[],links:[]};function Ee(){const r={};for(const e of L)r[e.id]={count:0,errorCount:0,warnCount:0,lastLatencyMs:null,status:"idle",lastSeenAt:null};return r}function H(r,e,t){return{id:r,title:t?.title??e,category:t?.category??"all",service:t?.service??"",level:t?.level??"ALL",search:t?.search??"",requestId:t?.requestId??"",file:t?.file??"",paused:t?.paused??!1,autoScroll:t?.autoScroll??!0,bookmarksOnly:t?.bookmarksOnly??!1,bufferedCount:t?.bufferedCount??0}}function At(r,e,t){return t>0?"error":e>0?"warn":r>0?"ok":"idle"}function z(r,e){return r===null?e:e===null||r>=e?r:e}function G(r,e){const t=new Map;for(const a of L)t.set(a.id,{count:0,errorCount:0,warnCount:0,lastLatencyMs:null,lastSeenAt:null});for(const a of r){const o=Q(a.node,a.service,a.message);if(o===null)continue;const l=t.get(o);if(l===void 0)continue;l.count+=1;const c=x.severityRank(a.level);c>=4?l.errorCount+=1:c===3&&(l.warnCount+=1),a.duration_ms!==null&&(l.lastLatencyMs=a.duration_ms),l.lastSeenAt=z(l.lastSeenAt,a.timestamp)}const s=new Map;for(const a of e.nodes){const o=Q(a.id,a.label,a.role);if(o===null)continue;const l=s.get(o)??{count:0,errorCount:0,warnCount:0,latencyMs:null,lastSeenAt:null};l.count+=a.requests_processed,l.errorCount+=a.error_count,l.warnCount+=a.warn_count,a.avg_latency_ms>0&&(l.latencyMs=l.latencyMs===null?a.avg_latency_ms:Math.max(l.latencyMs,a.avg_latency_ms)),l.lastSeenAt=z(l.lastSeenAt,a.last_seen_at),s.set(o,l)}const i=Ee();for(const a of L){const o=t.get(a.id),l=s.get(a.id),c=Math.max(o?.count??0,l?.count??0),d=Math.max(o?.errorCount??0,l?.errorCount??0),u=Math.max(o?.warnCount??0,l?.warnCount??0),p=o?.lastLatencyMs??l?.latencyMs??null,v=z(o?.lastSeenAt??null,l?.lastSeenAt??null);i[a.id]={count:c,errorCount:d,warnCount:u,lastLatencyMs:p,status:At(c,u,d),lastSeenAt:v}}return i}function j(r){let e=0,t=0;for(const s of r){const i=x.severityRank(s.level);i>=4?e+=1:i===3&&(t+=1)}return{errorCount:e,warnCount:t}}class Ct extends St{#e=2;constructor(){const e=H("tab-1","Stream #1");super({activeView:"overview",connection:"polling",runtimeEnabled:!0,logLevel:Lt,outDirectory:"out",entries:[],traces:[],topology:Et,files:[],parsers:[],categories:[],services:[],tabs:[e],activeTabId:e.id,secondaryTabId:null,splitView:!1,bookmarks:new Set,selectedTraceId:null,selectedLogId:null,drawerOpen:!1,nodeMetrics:Ee(),errorCount:0,warnCount:0,latestId:0})}getActiveTab(){const e=this.get("activeTabId"),t=this.get("tabs"),s=t.find(a=>a.id===e);if(s!==void 0)return s;const i=t[0];return i!==void 0?i:H("tab-1","Stream #1")}getSecondaryTab(){const e=this.get("secondaryTabId");return e===null?null:this.getTab(e)}getTab(e){return this.get("tabs").find(t=>t.id===e)??null}getSelectedLog(){const e=this.get("selectedLogId");return e===null?null:this.get("entries").find(t=>t.id===e)??null}getSelectedTrace(){const e=this.get("selectedTraceId");return e===null?null:this.get("traces").find(t=>t.request_id===e)??null}setConnection(e){this.set("connection",e)}setRuntimeEnabled(e){const t=this.get("connection"),s=e?t==="paused"?"polling":t:"paused";this.update({runtimeEnabled:e,connection:s})}setLogLevel(e){this.set("logLevel",e)}ingestEntries(e,t=!1){if(e.length===0&&!t)return 0;const s=t?[]:this.get("entries"),i=new Map;for(const y of s)i.set(y.id,y);let a=0;for(const y of e)i.has(y.id)||(a+=1),i.set(y.id,y);const o=Array.from(i.values()).sort((y,w)=>y.id-w.id),l=o.length>ge?o.slice(o.length-ge):o;let c=this.get("latestId");const d=l[l.length-1];d!==void 0&&d.id>c&&(c=d.id);const{errorCount:u,warnCount:p}=j(l),v=G(l,this.get("topology"));let m=this.get("tabs");return!t&&a>0&&m.some(w=>w.paused)&&(m=m.map(w=>w.paused?{...w,bufferedCount:w.bufferedCount+a}:w)),this.update({entries:l,latestId:c,errorCount:u,warnCount:p,nodeMetrics:v,tabs:m}),a}setStatus(e){const t=this.get("connection"),s=e.enabled?t==="paused"?"polling":t:"paused";this.update({runtimeEnabled:e.enabled,connection:s,logLevel:e.log_level,outDirectory:e.out_directory,categories:e.categories,services:e.services,parsers:e.parsers,errorCount:Math.max(e.error_count,j(this.get("entries")).errorCount),warnCount:Math.max(e.warn_count,j(this.get("entries")).warnCount)})}setTraces(e,t){const s=this.get("selectedTraceId"),a=s!==null&&e.some(o=>o.request_id===s)?s:e[0]?.request_id??null;this.update({traces:e,topology:t,selectedTraceId:a,nodeMetrics:G(this.get("entries"),t)})}setFiles(e){this.set("files",e)}setActiveView(e){this.set("activeView",e)}addTab(e){const t=this.#e;this.#e+=1;const s=H(`tab-${t}`,`Stream #${t}`,e),i=[...this.get("tabs"),s];return this.update({tabs:i,activeTabId:s.id}),s}closeTab(e){const t=this.get("tabs");if(t.length<=1)return;const s=t.findIndex(u=>u.id===e);if(s===-1)return;const i=t.filter(u=>u.id!==e),a=i[Math.min(s,i.length-1)]??i[0];if(a===void 0)return;const o=this.get("activeTabId"),l=o===e?a.id:o;let c=this.get("secondaryTabId"),d=this.get("splitView");c===e?(c=(i.find(p=>p.id!==l)??null)?.id??null,c===null&&(d=!1)):c===l&&(c=(i.find(p=>p.id!==l)??null)?.id??null,c===null&&(d=!1)),this.update({tabs:i,activeTabId:l,secondaryTabId:c,splitView:d})}activateTab(e){if(!this.get("tabs").some(i=>i.id===e))return;const s=this.get("secondaryTabId");if(this.get("splitView")&&s===e){const i=this.get("activeTabId");this.update({activeTabId:e,secondaryTabId:i!==e?i:null});return}this.set("activeTabId",e)}setSecondaryTab(e){if(e===null){this.update({secondaryTabId:null,splitView:!1});return}this.get("tabs").some(t=>t.id===e)&&this.set("secondaryTabId",e)}updateTab(e,t){const s=this.get("tabs");let i=!1;const a=s.map(o=>{if(o.id!==e)return o;i=!0;const l=o.paused&&t.paused===!1;return{...o,...t,bufferedCount:l?0:t.bufferedCount??o.bufferedCount}});i&&this.set("tabs",a)}toggleSplitView(){if(this.get("splitView")){this.set("splitView",!1);return}const t=this.get("tabs"),s=this.get("activeTabId"),i=t.find(l=>l.id!==s);if(i!==void 0){this.update({splitView:!0,secondaryTabId:i.id});return}const a=this.#e;this.#e+=1;const o=H(`tab-${a}`,`Stream #${a}`);this.update({tabs:[...t,o],splitView:!0,secondaryTabId:o.id})}toggleBookmark(e){const t=new Set(this.get("bookmarks"));let s;return t.has(e)?(t.delete(e),s=!1):(t.add(e),s=!0),this.set("bookmarks",t),s}openTrace(e){this.update({selectedTraceId:e,activeView:"traces"})}openLogInspector(e){this.update({selectedLogId:e,drawerOpen:!0})}closeInspector(){this.set("drawerOpen",!1)}openServiceInTerminal(e){const t=this.getActiveTab();this.updateTab(t.id,{category:"all",service:e,file:"",requestId:"",paused:!1,bufferedCount:0}),this.setActiveView("terminal")}openFileInTerminal(e){const t=this.getActiveTab();this.updateTab(t.id,{category:"all",service:"",file:e,requestId:"",paused:!1,bufferedCount:0}),this.setActiveView("terminal")}openTraceInTerminal(e){const t=this.getActiveTab();this.updateTab(t.id,{category:"all",service:"",file:"",requestId:e,paused:!1,bufferedCount:0}),this.setActiveView("terminal")}clearSimulatedEntries(){const e=this.get("entries").filter(o=>!o.simulated),{errorCount:t,warnCount:s}=j(e),i=this.get("selectedLogId"),a=i!==null&&e.some(o=>o.id===i);this.update({entries:e,errorCount:t,warnCount:s,nodeMetrics:G(e,this.get("topology")),selectedLogId:a?i:null,drawerOpen:a?this.get("drawerOpen"):!1})}}const It=2500,xt=3e3,Mt=1e3;class B{#e;#t;#s;#a;#i;#n;#r;#c;#o=null;#l=null;#p=null;#d=null;#u=null;#h=!1;#g=!1;#f=!1;constructor(e,t,s){this.#e=e,this.#t=t,this.#s=s?.pollIntervalMs??It,this.#a=s?.reconnectDelayMs??xt,this.#i=s?.streamUrl??"/api/v1/stream",this.#n=s?.initialLogLimit??Mt,this.#r=s?.onConnectionChange,this.#c=s?.onError}start(){this.#h||(this.#h=!0,this.#u=new AbortController,this.refreshAll(),this.#b(),this.#l=setInterval(()=>{this.pollIncremental()},this.#s))}stop(){this.#h=!1,this.#g=!1,this.#l!==null&&(clearInterval(this.#l),this.#l=null),this.#p!==null&&(clearTimeout(this.#p),this.#p=null),this.#d!==null&&(clearTimeout(this.#d),this.#d=null),this.#m(),this.#u!==null&&(this.#u.abort(),this.#u=null)}async refreshAll(){const e=this.#u?.signal;try{const[t,s,i,a]=await Promise.all([this.#e.getStatus(e),this.#e.getLogs({limit:this.#n},e),this.#e.getTraces(e),this.#e.getFiles(e)]);this.#t.setStatus(t),this.#t.ingestEntries(s.entries,!0),this.#t.setTraces(i.traces,i.topology),this.#t.setFiles(a.files),this.#v(!0)}catch(t){if(B.#_(t))return;this.#y("offline"),this.#c?.(t)}}async pollIncremental(){if(!this.#h||this.#f)return;this.#f=!0;const e=this.#u?.signal;try{const t=this.#t.get("latestId"),[s,i,a]=await Promise.all([this.#e.getStatus(e),this.#e.getLogs({afterId:t,limit:500},e),this.#e.getTraces(e)]);this.#t.setStatus(s),i.entries.length>0&&this.#t.ingestEntries(i.entries,!1),this.#t.setTraces(a.traces,a.topology),this.#v(!0)}catch(t){if(B.#_(t))return;this.#y("offline"),this.#c?.(t)}finally{this.#f=!1}}#b(){if(!this.#h||typeof EventSource>"u")return;this.#m();const e=new EventSource(this.#i);this.#o=e,e.onopen=()=>{this.#g=!0,this.#v(!0)},e.onerror=()=>{this.#g=!1,this.#m(),this.#v(!0),this.#h&&this.#p===null&&(this.#p=setTimeout(()=>{this.#p=null,this.#b()},this.#a))};const t=s=>{this.#w(s.type,s.data)};e.onmessage=t,e.addEventListener("entries",t),e.addEventListener("simulation",t),e.addEventListener("cleared",t),e.addEventListener("log",t)}#m(){this.#o!==null&&(this.#o.close(),this.#o=null)}#w(e,t){if(t.trim().length===0)return;let s;try{s=JSON.parse(t)}catch{return}if(e==="cleared"||s.kind==="cleared"){this.#t.clearSimulatedEntries(),this.#$();return}Array.isArray(s.new_entries)&&s.new_entries.length>0&&(this.#t.ingestEntries(s.new_entries,!1),this.#$())}#$(){this.#d!==null||!this.#h||(this.#d=setTimeout(()=>{this.#d=null,this.#T()},250))}async#T(){const e=this.#u?.signal;try{const[t,s,i]=await Promise.all([this.#e.getStatus(e),this.#e.getTraces(e),this.#e.getFiles(e)]);this.#t.setStatus(t),this.#t.setTraces(s.traces,s.topology),this.#t.setFiles(i.files)}catch(t){B.#_(t)||this.#c?.(t)}}#v(e){let t;e?this.#t.get("runtimeEnabled")?this.#g?t="live":t="polling":t="paused":t="offline",this.#y(t)}#y(e){this.#t.get("connection")!==e&&(this.#t.setConnection(e),this.#r?.(e))}static#_(e){return e instanceof Error&&e.name==="AbortError"}}const fe="facepay-log-terminal-theme";function Ot(r){return r==="dark"||r==="light"}class Nt{#e;#t=new Set;#s;constructor(e=new V,t="dark"){this.#e=e;const s=this.#e.read(fe);this.#s=s!==null&&Ot(s)?s:t,this.#a()}get theme(){return this.#s}setTheme(e){if(this.#s!==e){this.#s=e,this.#e.write(fe,e),this.#a();for(const t of[...this.#t])t(e)}}toggle(){const e=this.#s==="dark"?"light":"dark";return this.setTheme(e),e}subscribe(e){return this.#t.add(e),()=>{this.#t.delete(e)}}#a(){typeof document<"u"&&document.documentElement!==null&&(document.documentElement.dataset.theme=this.#s)}}const Pt=3800;class Ft{#e=new Set;#t=1;show(e,t="info",s=Pt){const i=this.#t;this.#t+=1;const a={id:i,message:e,kind:t,durationMs:s};return this.#s({type:"push",toast:a}),i}dismiss(e){this.#s({type:"dismiss",id:e})}clear(){this.#s({type:"clear"})}subscribe(e){return this.#e.add(e),()=>{this.#e.delete(e)}}#s(e){for(const t of[...this.#e])t(e)}}const Dt=new Set(["overview","pipeline","terminal","traces","settings"]);function be(r){const e=r.replace(/^#\/?/,"").trim().toLowerCase();return Dt.has(e)?e:null}class qt{#e;#t;#s=null;#a=null;#i=!1;constructor(e,t=document){this.#e=e,this.#t=t}start(){if(this.#i)return;this.#i=!0,this.#s=new AbortController;const e=be(window.location.hash);e!==null&&this.#e.setActiveView(e),this.#a=this.#e.subscribe("activeView",t=>{this.#n(t)},{immediate:!0}),window.addEventListener("hashchange",()=>{const t=be(window.location.hash);t!==null&&t!==this.#e.get("activeView")&&this.#e.setActiveView(t)},{signal:this.#s.signal})}navigate(e){this.#e.setActiveView(e)}destroy(){this.#i=!1,this.#a?.(),this.#a=null,this.#s?.abort(),this.#s=null}#n(e){const t=O("section[data-view]",this.#t);for(const i of t){const o=i.dataset.view===e;i.classList.toggle("is-active",o),i.classList.toggle("is-hidden",!o),i.setAttribute("aria-hidden",o?"false":"true")}typeof document<"u"&&document.body!==null&&(document.body.dataset.activeView=e);const s=`#${e}`;if(window.location.hash!==s)try{window.history.replaceState(null,"",s)}catch{window.location.hash=s}}}function Rt(r=""){const e=new V,t=new Nt(e,"dark"),s=new D(e),i=new te(r),a=new Ct,o=new Ft,l=new $t,c=new qt(a),d=new AbortController,u=[];let p=!1;const v=new B(i,a,{onConnectionChange:w=>{w==="live"&&p?(p=!1,o.show(s.t("toast.streamReconnected"),"ok")):w==="offline"&&!p&&(p=!0,o.show(s.t("toast.streamFallbackPolling"),"warn"))}}),m=w=>(u.push(w),w),y=()=>{d.abort(),v.stop(),c.destroy(),l.clear(),o.clear();for(let w=u.length-1;w>=0;w-=1){const f=u[w];f!==void 0&&(typeof f=="function"?f():f.destroy())}u.length=0};return{storage:e,theme:t,i18n:s,api:i,store:a,stream:v,toast:o,bus:l,router:c,signal:d.signal,use:m,dispose:y}}class Bt{ctx;#e=!1;constructor(e=""){this.ctx=Rt(e)}start(){if(this.#e)return this;this.#e=!0;const e=()=>{this.#t(),this.ctx.router.start(),this.ctx.stream.start()};return document.readyState==="loading"?document.addEventListener("DOMContentLoaded",e,{once:!0,signal:this.ctx.signal}):e(),this}destroy(){this.#e=!1,this.ctx.dispose()}#t(){document.body!==null&&this.ctx.use(new Ne(document.body,this.ctx.i18n).mount());const e=h("#topbar");e!==null&&this.ctx.use(new He(e,this.ctx).mount());const t=h("#sidebar");t!==null&&this.ctx.use(new q(t,this.ctx).mount());const s=h("#view-overview");s!==null&&this.ctx.use(new We(s,this.ctx).mount());const i=h("#view-pipeline");i!==null&&this.ctx.use(new Qe(i,this.ctx).mount());const a=h("#view-terminal");a!==null&&this.ctx.use(new pt(a,this.ctx).mount());const o=h("#view-traces");o!==null&&this.ctx.use(new gt(o,this.ctx).mount());const l=h("#view-settings");l!==null&&this.ctx.use(new it(l,this.ctx).mount());const c=h("#inspector-drawer"),d=h("#inspector-backdrop");c!==null&&this.ctx.use(new nt(c,d,this.ctx).mount());const u=h("#statusbar");u!==null&&this.ctx.use(new bt(u,this.ctx.store,this.ctx.i18n).mount());const p=h("#toast-stack");p!==null&&this.ctx.use(new Tt(p,this.ctx.toast).mount())}}const Vt=new Bt().start();["localhost","127.0.0.1"].includes(window.location.hostname)&&(window.__facepayLogTerminal=Vt);
