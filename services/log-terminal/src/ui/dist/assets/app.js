(function(){const e=document.createElement("link").relList;if(e&&e.supports&&e.supports("modulepreload"))return;for(const i of document.querySelectorAll('link[rel="modulepreload"]'))s(i);new MutationObserver(i=>{for(const a of i)if(a.type==="childList")for(const n of a.addedNodes)n.tagName==="LINK"&&n.rel==="modulepreload"&&s(n)}).observe(document,{childList:!0,subtree:!0});function t(i){const a={};return i.integrity&&(a.integrity=i.integrity),i.referrerPolicy&&(a.referrerPolicy=i.referrerPolicy),i.crossOrigin==="use-credentials"?a.credentials="include":i.crossOrigin==="anonymous"?a.credentials="omit":a.credentials="same-origin",a}function s(i){if(i.ep)return;i.ep=!0;const a=t(i);fetch(i.href,a)}})();const Re={"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"},Xe={...Re,"`":"&#96;"},Te=["B","KB","MB","GB","TB"];function m(r,e=document){return e.querySelector(r)}function R(r,e=document){return Array.from(e.querySelectorAll(r))}function o(r){return r.replace(/[&<>"']/g,e=>Re[e]??e)}function v(r){return r.replace(/[&<>"'`]/g,e=>Xe[e]??e)}function se(r){const e=r.trim();if(e.length===0)return"--:--:--";const t=new Date(e);if(!Number.isNaN(t.getTime())){const i=String(t.getHours()).padStart(2,"0"),a=String(t.getMinutes()).padStart(2,"0"),n=String(t.getSeconds()).padStart(2,"0"),l=String(t.getMilliseconds()).padStart(3,"0");return`${i}:${a}:${n}.${l}`}return/(\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?)/.exec(e)?.[1]??e}function Ye(r){if(!Number.isFinite(r)||r<=0)return"0 B";let e=r,t=0;for(;e>=1024&&t<Te.length-1;)e/=1024,t+=1;const s=Te[t]??"B";return t===0?`${Math.round(e)} ${s}`:`${e>=100?e.toFixed(0):e.toFixed(1)} ${s}`}class S{root;#e=new AbortController;#t=[];#s=!1;constructor(e){this.root=e}get isMounted(){return this.#s}get signal(){return this.#e.signal}on(e,t,s,i){const a=i===void 0?{signal:this.#e.signal}:{...i,signal:this.#e.signal};return e.addEventListener(t,s,a),this}own(e){return this.#t.push(e),e}mount(){return this.#s?this:(this.#e.signal.aborted&&(this.#e=new AbortController),this.#s=!0,this.onMount(),this)}onDestroy(){}destroy(){if(!(!this.#s&&this.#t.length===0)){this.#s&&(this.onDestroy(),this.#s=!1),this.#e.abort();for(let e=this.#t.length-1;e>=0;e-=1){const t=this.#t[e];t!==void 0&&t()}this.#t=[]}}}const $e="__facepay_storage_probe__";class U{#e=new Map;#t;constructor(e){if(e!==void 0){this.#t=e;return}this.#t=U.#s()}read(e){if(this.#t!==null)try{return this.#t.getItem(e)}catch{return this.#e.get(e)??null}return this.#e.get(e)??null}write(e,t){if(this.#t!==null)try{this.#t.setItem(e,t);return}catch{this.#e.set(e,t);return}this.#e.set(e,t)}remove(e){if(this.#t!==null)try{this.#t.removeItem(e)}catch{this.#e.delete(e)}this.#e.delete(e)}static#s(){try{if(typeof window>"u"||!("localStorage"in window))return null;const e=window.localStorage;return e.setItem($e,"1"),e.removeItem($e),e}catch{return null}}}const Qe="en";function qe(r){return r==="en"||r==="ru"||r==="es-UY"}const be={"nav.brandSubtitle":"Biometric POS Log Terminal","nav.sectionWorkspace":"Workspace","nav.sectionActions":"Simulation","nav.overview":"Overview","nav.services":"Services","nav.pipeline":"Live Pipeline","nav.terminal":"Log Terminal","nav.traces":"Traces","nav.files":"Log Files","nav.settings":"Settings","nav.quickSimulate":"Quick Simulate","topbar.runtimeOn":"Capture ON","topbar.runtimeOff":"Capture OFF","topbar.statusLive":"Live SSE","topbar.statusPolling":"Polling","topbar.statusPaused":"Paused","topbar.statusOffline":"Offline","topbar.themeDark":"Dark theme","topbar.themeLight":"Light theme","topbar.themeToggle":"Toggle theme","topbar.languageLabel":"Language","topbar.refresh":"Refresh","topbar.errors":"Errors","topbar.warnings":"Warnings","topbar.traces":"Traces","topbar.entries":"Entries","overview.title":"System Overview","overview.subtitle":"Real-time observability across FacePay POS services, biometric workers, and payment flows.","overview.kpiTotalEntries":"Log Entries","overview.kpiActiveTraces":"Correlated Traces","overview.kpiErrors":"Errors","overview.kpiWarnings":"Warnings","overview.kpiFiles":"Discovered Files","overview.kpiLogLevel":"Active Log Level","overview.servicesTitle":"Services Health","overview.servicesEmpty":"No service activity ingested yet. Start the stand or run a simulation.","overview.categoriesTitle":"Log Sources by Category","overview.recentTracesTitle":"Recent End-to-End Flows","overview.recentTracesEmpty":"No correlated traces yet. Simulate an operation to inspect a full flow.","overview.openInTerminal":"Open in terminal","overview.inspectTrace":"Inspect trace","overview.quickActionsTitle":"Simulate a Payment Flow","overview.simulateDesc":"Generate realistic redacted end-to-end telemetry across all 8 pipeline stages.","overview.filesCount":"{count} files","overview.entriesCount":"{count} entries","overview.viewAllTraces":"All traces","overview.viewPipeline":"Open pipeline","pipeline.title":"Biometric Pipeline","pipeline.subtitle":"Watch the live biometric payment flow from Android POS capture to hash-chained audit.","pipeline.animateFlow":"Animate flow","pipeline.animating":"Animating...","pipeline.stopAnimation":"Stop animation","pipeline.selectTrace":"Select trace","pipeline.noTraces":"No traces available","pipeline.liveFlow":"Live architecture topology","pipeline.stepLabel":"Step {step}","pipeline.requests":"Events","pipeline.errors":"Errors","pipeline.warnings":"Warnings","pipeline.latency":"Latency","pipeline.filterLogs":"Filter terminal logs","pipeline.clearSelection":"Clear selection","pipeline.legendIdle":"Idle","pipeline.legendOk":"Healthy","pipeline.legendWarn":"Warning","pipeline.legendError":"Error","pipeline.selectedNodeTitle":"Selected Stage","pipeline.protocolLabel":"Protocol","pipeline.hopsTitle":"Trace Hops","pipeline.noHops":"Select or simulate a trace to inspect stage-by-stage latency.","terminal.title":"Log Terminal","terminal.subtitle":"Multi-tab live log stream with regex search, split panes, bookmarks, and export.","terminal.newTab":"New tab","terminal.closeTab":"Close tab","terminal.defaultTabTitle":"Stream #{num}","terminal.splitView":"Split screen","terminal.singleView":"Single pane","terminal.searchPlaceholder":"Filter by text, service, or /regex/...","terminal.requestIdPlaceholder":"request_id...","terminal.allCategories":"All categories","terminal.allServices":"All services","terminal.allLevels":"All levels","terminal.pause":"Pause","terminal.resume":"Resume","terminal.autoScroll":"Auto-scroll","terminal.bookmarksOnly":"Bookmarks","terminal.clearFilters":"Reset filters","terminal.export":"Export","terminal.exportJsonl":"Export JSONL","terminal.exportJson":"Export JSON","terminal.exportCsv":"Export CSV","terminal.exportLog":"Export plain .log","terminal.bufferedNotice":"{count} new entries buffered while paused","terminal.showingCount":"Showing {shown} of {total}","terminal.emptyTitle":"No matching log entries","terminal.emptyHint":"Adjust active filters, switch category, or trigger a simulated flow.","terminal.simulatedBadge":"SIM","terminal.bookmarkAdd":"Bookmark entry","terminal.bookmarkRemove":"Remove bookmark","terminal.colTime":"Time","terminal.colLevel":"Level","terminal.colService":"Service","terminal.colMessage":"Message","terminal.colTrace":"Trace","terminal.clearSimulated":"Clear simulated","terminal.fileFilterActive":"File: {file}","traces.title":"Correlated Traces","traces.subtitle":"Inspect multi-service request timelines correlated by request_id across NATS and REST.","traces.listTitle":"Captured Flows","traces.detailTitle":"Trace Timeline","traces.emptyList":"No traces recorded yet. Run a flow or trigger a simulator scenario.","traces.selectHint":"Select a trace from the list to inspect its hops and correlated log entries.","traces.duration":"Total duration","traces.hopsCount":"{count} hops","traces.status":"Status","traces.outcome":"Outcome","traces.currentNode":"Last stage","traces.timelineTitle":"Stage Breakdown","traces.relatedLogsTitle":"Correlated Logs","traces.openLogs":"Open in terminal","traces.replayInPipeline":"Replay in pipeline","traces.startedAt":"Started","traces.updatedAt":"Updated","traces.flowKind":"Flow","traces.noRelatedLogs":"No log entries found for this trace.","settings.title":"Settings","settings.subtitle":"Control runtime log capture, verbosity levels, and registered Rust parsers.","settings.captureTitle":"Runtime Capture","settings.captureDesc":"Enable or pause real-time file tailing and SSE broadcasting.","settings.captureEnabled":"Capture active","settings.captureDisabled":"Capture paused","settings.logLevelTitle":"Log Verbosity Control","settings.logLevelDesc":"Writes out/logs/.log-level for local services and/or Docker containers.","settings.scopeBoth":"Local + Docker","settings.scopeLocal":"Local only","settings.scopeDocker":"Docker only","settings.localLevel":"Local level","settings.dockerLevel":"Docker level","settings.sourceLabel":"Source: {source}","settings.applyLevel":"Apply level","settings.filesTitle":"Discovered Files","settings.filesDesc":"Files currently tailed under the configured out/ directory.","settings.filesEmpty":"No log or report files discovered under out/ yet.","settings.filePath":"Path","settings.fileCategory":"Category","settings.fileService":"Service","settings.fileSize":"Size","settings.fileLines":"Lines","settings.fileAction":"Action","settings.openFile":"Open","settings.parsersTitle":"Registered Parsers","settings.parsersDesc":"Active log line parsers decoding structured and transcript streams.","settings.outDirLabel":"Output directory","settings.simulatorTitle":"Flow Simulator","settings.simulatorDesc":"Inject synthetic FacePay payment scenarios without modifying real log files.","settings.clearSimulated":"Clear simulated entries","drawer.title":"Log Entry Inspector","drawer.close":"Close","drawer.copyJson":"Copy JSON","drawer.copied":"Copied","drawer.filterByTrace":"Filter trace","drawer.filterByService":"Filter service","drawer.filterByFile":"Filter file","drawer.bookmark":"Bookmark","drawer.bookmarked":"Bookmarked","drawer.metadata":"Metadata","drawer.fields":"Structured Fields","drawer.noFields":"No extra structured fields.","drawer.rawJson":"Normalized JSON","drawer.fieldTimestamp":"Timestamp","drawer.fieldLevel":"Severity","drawer.fieldCategory":"Category","drawer.fieldService":"Service","drawer.fieldNode":"Pipeline Node","drawer.fieldTarget":"Target","drawer.fieldRequestId":"Request ID","drawer.fieldSpan":"Span","drawer.fieldDuration":"Duration","drawer.fieldDecision":"Decision","drawer.fieldOutcome":"Outcome","drawer.fieldFile":"File & Line","drawer.fieldFormat":"Parser Format","toast.simulationStarted":"Simulated {scenario} ({count} entries, {requestId})","toast.simulationCleared":"Cleared all simulated entries","toast.simulationError":"Simulation failed: {message}","toast.logLevelUpdated":"Log level updated (local: {local}, docker: {docker})","toast.logLevelError":"Failed to update log level: {message}","toast.runtimeToggledOn":"Log capture resumed","toast.runtimeToggledOff":"Log capture paused","toast.runtimeToggleError":"Failed to toggle capture: {message}","toast.copiedJson":"Log JSON copied to clipboard","toast.copyFailed":"Could not copy to clipboard","toast.streamReconnected":"Live SSE stream connected","toast.streamFallbackPolling":"SSE disconnected — using background polling","toast.apiError":"API error: {message}","node.androidPos.title":"Android POS","node.androidPos.subtitle":"CameraX, BestShot & Smile Liveness","node.gateway.title":"HTTPS Gateway","node.gateway.subtitle":"mTLS, Anti-Replay & Rate Limit","node.nats.title":"NATS JetStream","node.nats.subtitle":"Protobuf RPC & Event Bus","node.biometricWorker.title":"Biometric Worker","node.biometricWorker.subtitle":"MiniFASNet Liveness & SFace 128-D","node.identityService.title":"Identity Service","node.identityService.subtitle":"Enrollment & 1:N Thresholds","node.storage.title":"Qdrant & Postgres","node.storage.subtitle":"Face Vectors & Relational Store","node.paymentAdapter.title":"Payment Adapter","node.paymentAdapter.subtitle":"Sale, Void & Bank Simulator","node.auditService.title":"Audit Service","node.auditService.subtitle":"SHA-256 Hash-Chained Trail","category.all":"All","category.services":"Services","category.docker":"Docker","category.android":"Android","category.xtask":"xtask","category.stand":"Stand","category.tests":"Tests","category.reports":"Reports","scenario.happyPayment":"Happy Payment","scenario.spoofBlocked":"Spoof Blocked","scenario.enrollment":"Enrollment","scenario.bankDecline":"Bank Decline","scenario.clear":"Clear Simulated","level.off":"Off","level.offDesc":"Silence file logs completely (errors stay minimal).","level.important":"Important","level.importantDesc":"Balanced INFO/WARN/ERROR operational telemetry.","level.all":"All (Debug/Trace)","level.allDesc":"Full diagnostic trace across every service and span.","services.title":"Microservice Health","services.subtitle":"Live status, latency, and throughput across all 8 FacePay POS pipeline stages.","files.title":"Discovered Files","files.subtitle":"Browse, filter, open, and export every log and report file monitored under out/.","files.searchPlaceholder":"Filter files by path, service, or category...","files.allCategories":"All categories","layout.closeTile":"Hide tile","layout.restoreTiles":"Restore hidden tiles","layout.hiddenCount":"{count} hidden","layout.widenTile":"Widen tile","layout.shrinkTile":"Shrink tile","layout.dragToResize":"Drag to resize panes (double-click to reset)"},Ze={"nav.brandSubtitle":"Terminal de logs POS biométrico","nav.sectionWorkspace":"Espacio de trabajo","nav.sectionActions":"Simulación","nav.overview":"Resumen","nav.services":"Servicios","nav.pipeline":"Flujo en vivo","nav.terminal":"Terminal de logs","nav.traces":"Trazas","nav.files":"Archivos","nav.settings":"Ajustes","nav.quickSimulate":"Simulación rápida","topbar.runtimeOn":"Captura ACTIVA","topbar.runtimeOff":"Captura APAGADA","topbar.statusLive":"SSE en vivo","topbar.statusPolling":"Sondeo","topbar.statusPaused":"Pausado","topbar.statusOffline":"Sin conexión","topbar.themeDark":"Tema oscuro","topbar.themeLight":"Tema claro","topbar.themeToggle":"Cambiá el tema","topbar.languageLabel":"Idioma","topbar.refresh":"Actualizá","topbar.errors":"Errores","topbar.warnings":"Avisos","topbar.traces":"Trazas","topbar.entries":"Entradas","overview.title":"Resumen del sistema","overview.subtitle":"Mirá la observabilidad en vivo de los servicios FacePay POS, biometría y pagos.","overview.kpiTotalEntries":"Entradas de log","overview.kpiActiveTraces":"Trazas correlacionadas","overview.kpiErrors":"Errores","overview.kpiWarnings":"Advertencias","overview.kpiFiles":"Archivos detectados","overview.kpiLogLevel":"Nivel de log activo","overview.servicesTitle":"Estado de los servicios","overview.servicesEmpty":"Todavía no llegó actividad de servicios. Levantá el entorno o simulá una operación.","overview.categoriesTitle":"Fuentes por categoría","overview.recentTracesTitle":"Flujos recientes punta a punta","overview.recentTracesEmpty":"Todavía no hay trazas correlacionadas. Simulá una operación para ver el recorrido completo.","overview.openInTerminal":"Abrí en la terminal","overview.inspectTrace":"Mirá la traza","overview.quickActionsTitle":"Simulá una operación","overview.simulateDesc":"Generá telemetría realista y anonimizada a lo largo de las 8 etapas del pipeline.","overview.filesCount":"{count} archivos","overview.entriesCount":"{count} entradas","overview.viewAllTraces":"Todas las trazas","overview.viewPipeline":"Abrí el flujo","pipeline.title":"Flujo biométrico","pipeline.subtitle":"Mirá el flujo biométrico en vivo desde la captura en Android POS hasta la auditoría encadenada.","pipeline.animateFlow":"Animá el recorrido","pipeline.animating":"Animando...","pipeline.stopAnimation":"Detené la animación","pipeline.selectTrace":"Elegí una traza","pipeline.noTraces":"No hay trazas disponibles","pipeline.liveFlow":"Topología de arquitectura en vivo","pipeline.stepLabel":"Paso {step}","pipeline.requests":"Eventos","pipeline.errors":"Errores","pipeline.warnings":"Avisos","pipeline.latency":"Latencia","pipeline.filterLogs":"Filtrá logs de esta etapa","pipeline.clearSelection":"Limpiá la selección","pipeline.legendIdle":"Inactivo","pipeline.legendOk":"Saludable","pipeline.legendWarn":"Advertencia","pipeline.legendError":"Error","pipeline.selectedNodeTitle":"Etapa seleccionada","pipeline.protocolLabel":"Protocolo","pipeline.hopsTitle":"Saltos de la traza","pipeline.noHops":"Elegí o simulá una traza para revisar la latencia paso a paso.","terminal.title":"Terminal de logs","terminal.subtitle":"Seguí el stream en vivo con pestañas múltiples, regex, pantalla dividida, marcadores y exportación.","terminal.newTab":"Abrí una pestaña nueva","terminal.closeTab":"Cerrá la pestaña","terminal.defaultTabTitle":"Flujo #{num}","terminal.splitView":"Dividí la pantalla","terminal.singleView":"Panel único","terminal.searchPlaceholder":"Filtrá por texto, servicio o /regex/...","terminal.requestIdPlaceholder":"Filtrá por request_id...","terminal.allCategories":"Todas las categorías","terminal.allServices":"Todos los servicios","terminal.allLevels":"Todos los niveles","terminal.pause":"Pausá","terminal.resume":"Reanudá","terminal.autoScroll":"Auto-scroll","terminal.bookmarksOnly":"Marcadores","terminal.clearFilters":"Limpiá los filtros","terminal.export":"Exportá","terminal.exportJsonl":"Exportá JSONL","terminal.exportJson":"Exportá JSON","terminal.exportCsv":"Exportá CSV","terminal.exportLog":"Exportá .log plano","terminal.bufferedNotice":"{count} entradas nuevas en cola mientras estás en pausa","terminal.showingCount":"Mostrando {shown} de {total}","terminal.emptyTitle":"No hay entradas que coincidan","terminal.emptyHint":"Ajustá los filtros activos, cambiá de categoría o simulá una operación.","terminal.simulatedBadge":"SIM","terminal.bookmarkAdd":"Guardá marcador","terminal.bookmarkRemove":"Quitá marcador","terminal.colTime":"Hora","terminal.colLevel":"Nivel","terminal.colService":"Servicio","terminal.colMessage":"Mensaje","terminal.colTrace":"Traza","terminal.clearSimulated":"Limpiá los simulados","terminal.fileFilterActive":"Archivo: {file}","traces.title":"Trazas correlacionadas","traces.subtitle":"Revisá líneas de tiempo multiservicio correlacionadas por request_id entre REST y NATS.","traces.listTitle":"Flujos capturados","traces.detailTitle":"Línea de tiempo","traces.emptyList":"Todavía no se registraron trazas. Corré un flujo o simulá una operación.","traces.selectHint":"Elegí una traza de la lista para ver sus saltos y logs relacionados.","traces.duration":"Duración total","traces.hopsCount":"{count} saltos","traces.status":"Estado","traces.outcome":"Resultado","traces.currentNode":"Última etapa","traces.timelineTitle":"Detalle por etapa","traces.relatedLogsTitle":"Logs relacionados","traces.openLogs":"Abrí en la terminal","traces.replayInPipeline":"Reproducí en el flujo","traces.startedAt":"Inicio","traces.updatedAt":"Actualizado","traces.flowKind":"Tipo de flujo","traces.noRelatedLogs":"No se encontraron logs para esta traza.","settings.title":"Ajustes","settings.subtitle":"Controlá la captura en vivo, el nivel de detalle y los parsers registrados.","settings.captureTitle":"Captura en tiempo real","settings.captureDesc":"Activá o pausá el seguimiento de archivos y la transmisión SSE.","settings.captureEnabled":"Captura activa","settings.captureDisabled":"Captura pausada","settings.logLevelTitle":"Nivel de logs","settings.logLevelDesc":"Escribe out/logs/.log-level para servicios locales y/o contenedores Docker.","settings.scopeBoth":"Local + Docker","settings.scopeLocal":"Solo local","settings.scopeDocker":"Solo Docker","settings.localLevel":"Nivel local","settings.dockerLevel":"Nivel Docker","settings.sourceLabel":"Origen: {source}","settings.applyLevel":"Aplicá el nivel","settings.filesTitle":"Archivos detectados","settings.filesDesc":"Archivos monitoreados actualmente dentro del directorio out/.","settings.filesEmpty":"Todavía no se detectaron archivos de log ni reportes en out/.","settings.filePath":"Ruta","settings.fileCategory":"Categoría","settings.fileService":"Servicio","settings.fileSize":"Tamaño","settings.fileLines":"Líneas","settings.fileAction":"Acción","settings.openFile":"Abrí","settings.parsersTitle":"Parsers registrados","settings.parsersDesc":"Parsers activos que interpretan streams JSONL y salidas de texto.","settings.outDirLabel":"Directorio de salida","settings.simulatorTitle":"Simulador de flujos","settings.simulatorDesc":"Inyectá escenarios sintéticos de FacePay sin tocar los archivos reales.","settings.clearSimulated":"Limpiá los simulados","drawer.title":"Inspector de entrada","drawer.close":"Cerrá","drawer.copyJson":"Copiá el JSON","drawer.copied":"Copiado","drawer.filterByTrace":"Filtrá por traza","drawer.filterByService":"Filtrá por servicio","drawer.filterByFile":"Filtrá por archivo","drawer.bookmark":"Marcador","drawer.bookmarked":"Marcado","drawer.metadata":"Metadatos","drawer.fields":"Campos estructurados","drawer.noFields":"Sin campos estructurados adicionales.","drawer.rawJson":"JSON normalizado","drawer.fieldTimestamp":"Marca temporal","drawer.fieldLevel":"Severidad","drawer.fieldCategory":"Categoría","drawer.fieldService":"Servicio","drawer.fieldNode":"Nodo del flujo","drawer.fieldTarget":"Módulo","drawer.fieldRequestId":"Request ID","drawer.fieldSpan":"Span","drawer.fieldDuration":"Duración","drawer.fieldDecision":"Decisión","drawer.fieldOutcome":"Resultado","drawer.fieldFile":"Archivo y línea","drawer.fieldFormat":"Formato de parser","toast.simulationStarted":"Simulaste {scenario} ({count} entradas, {requestId})","toast.simulationCleared":"Limpiaste todas las entradas simuladas","toast.simulationError":"Falló la simulación: {message}","toast.logLevelUpdated":"Nivel actualizado (local: {local}, docker: {docker})","toast.logLevelError":"No se pudo actualizar el nivel: {message}","toast.runtimeToggledOn":"Reanudaste la captura de logs","toast.runtimeToggledOff":"Pausaste la captura de logs","toast.runtimeToggleError":"No se pudo cambiar la captura: {message}","toast.copiedJson":"Copiaste el JSON al portapapeles","toast.copyFailed":"No se pudo copiar al portapapeles","toast.streamReconnected":"Stream SSE conectado en vivo","toast.streamFallbackPolling":"SSE desconectado — usando sondeo en segundo plano","toast.apiError":"Error de API: {message}","node.androidPos.title":"Android POS","node.androidPos.subtitle":"CameraX, BestShot y prueba de sonrisa","node.gateway.title":"Gateway HTTPS","node.gateway.subtitle":"mTLS, anti-replay y límite de tasa","node.nats.title":"NATS JetStream","node.nats.subtitle":"RPC Protobuf y bus de eventos","node.biometricWorker.title":"Worker Biométrico","node.biometricWorker.subtitle":"Liveness MiniFASNet y SFace 128-D","node.identityService.title":"Servicio de Identidad","node.identityService.subtitle":"Enrolamiento y umbrales 1:N","node.storage.title":"Qdrant y Postgres","node.storage.subtitle":"Vectores faciales y base relacional","node.paymentAdapter.title":"Adaptador de Pagos","node.paymentAdapter.subtitle":"Venta, anulación y simulador bancario","node.auditService.title":"Servicio de Auditoría","node.auditService.subtitle":"Registro encadenado con SHA-256","category.all":"Todo","category.services":"Servicios","category.docker":"Docker","category.android":"Android","category.xtask":"xtask","category.stand":"Stand","category.tests":"Tests","category.reports":"Reportes","scenario.happyPayment":"Pago exitoso","scenario.spoofBlocked":"Spoof bloqueado","scenario.enrollment":"Enrolamiento","scenario.bankDecline":"Rechazo bancario","scenario.clear":"Limpiá los simulados","level.off":"Apagado","level.offDesc":"Silenciá los logs de archivo al mínimo.","level.important":"Importante","level.importantDesc":"Telemetría operativa balanceada INFO/WARN/ERROR.","level.all":"Todo (Debug/Trace)","level.allDesc":"Trazabilidad diagnóstica completa en cada servicio y span.","services.title":"Salud de microservicios","services.subtitle":"Mirá el estado en vivo, la latencia y el volumen en las 8 etapas de FacePay POS.","files.title":"Archivos detectados","files.subtitle":"Buscá, abrí y exportá cada archivo de log o reporte monitoreado dentro de out/.","files.searchPlaceholder":"Filtrá archivos por ruta, servicio o categoría...","files.allCategories":"Todas las categorías","layout.closeTile":"Ocultá el bloque","layout.restoreTiles":"Restaurá los ocultos","layout.hiddenCount":"{count} ocultos","layout.widenTile":"Ensanchá el bloque","layout.shrinkTile":"Volvé al ancho normal","layout.dragToResize":"Arrastrá para ajustar el ancho (doble clic para restablecer)"},et={"nav.brandSubtitle":"Терминал логов биометрического POS","nav.sectionWorkspace":"Рабочая область","nav.sectionActions":"Симуляция","nav.overview":"Обзор","nav.services":"Сервисы","nav.pipeline":"Поток процесса","nav.terminal":"Терминал логов","nav.traces":"Трейсы","nav.files":"Файлы логов","nav.settings":"Настройки","nav.quickSimulate":"Быстрая симуляция","topbar.runtimeOn":"Сбор ВКЛ","topbar.runtimeOff":"Сбор ВЫКЛ","topbar.statusLive":"Live SSE","topbar.statusPolling":"Опрос","topbar.statusPaused":"Пауза","topbar.statusOffline":"Офлайн","topbar.themeDark":"Тёмная тема","topbar.themeLight":"Светлая тема","topbar.themeToggle":"Переключить тему","topbar.languageLabel":"Язык","topbar.refresh":"Обновить","topbar.errors":"Ошибки","topbar.warnings":"Предупр.","topbar.traces":"Трейсы","topbar.entries":"Записи","overview.title":"Обзор системы","overview.subtitle":"Наблюдаемость в реальном времени по сервисам FacePay POS, биометрии и платёжным сценариям.","overview.kpiTotalEntries":"Записей логов","overview.kpiActiveTraces":"Коррелированных трейсов","overview.kpiErrors":"Ошибок","overview.kpiWarnings":"Предупреждений","overview.kpiFiles":"Найденных файлов","overview.kpiLogLevel":"Уровень логирования","overview.servicesTitle":"Состояние сервисов","overview.servicesEmpty":"События сервисов ещё не поступали. Запустите стенд или симуляцию.","overview.categoriesTitle":"Источники по категориям","overview.recentTracesTitle":"Последние сквозные операции","overview.recentTracesEmpty":"Коррелированных трейсов пока нет. Запустите симуляцию, чтобы увидеть прохождение запроса.","overview.openInTerminal":"Открыть в терминале","overview.inspectTrace":"Разобрать трейс","overview.quickActionsTitle":"Симуляция платёжного потока","overview.simulateDesc":"Генерация реалистичной обезличенной телеметрии по всем 8 этапам конвейера.","overview.filesCount":"{count} файлов","overview.entriesCount":"{count} записей","overview.viewAllTraces":"Все трейсы","overview.viewPipeline":"Открыть поток","pipeline.title":"Биометрический конвейер","pipeline.subtitle":"Наблюдайте живой поток биометрической оплаты от Android POS до хеш-цепочки аудита.","pipeline.animateFlow":"Анимировать путь","pipeline.animating":"Анимация...","pipeline.stopAnimation":"Остановить","pipeline.selectTrace":"Выбрать трейс","pipeline.noTraces":"Нет доступных трейсов","pipeline.liveFlow":"Живая топология архитектуры","pipeline.stepLabel":"Этап {step}","pipeline.requests":"События","pipeline.errors":"Ошибки","pipeline.warnings":"Предупр.","pipeline.latency":"Задержка","pipeline.filterLogs":"Открыть логи этапа","pipeline.clearSelection":"Сбросить выбор","pipeline.legendIdle":"Ожидание","pipeline.legendOk":"Норма","pipeline.legendWarn":"Предупреждение","pipeline.legendError":"Ошибка","pipeline.selectedNodeTitle":"Выбранный узел","pipeline.protocolLabel":"Протокол","pipeline.hopsTitle":"Шаги трейса","pipeline.noHops":"Выберите или симулируйте трейс, чтобы увидеть задержки по этапам.","terminal.title":"Терминал логов","terminal.subtitle":"Многовкладочный живой поток логов с поиском по regex, разделением экрана, закладками и экспортом.","terminal.newTab":"Новая вкладка","terminal.closeTab":"Закрыть вкладку","terminal.defaultTabTitle":"Поток #{num}","terminal.splitView":"Разделить экран","terminal.singleView":"Одна панель","terminal.searchPlaceholder":"Фильтр по тексту, сервису или /regex/...","terminal.requestIdPlaceholder":"request_id...","terminal.allCategories":"Все категории","terminal.allServices":"Все сервисы","terminal.allLevels":"Все уровни","terminal.pause":"Пауза","terminal.resume":"Продолжить","terminal.autoScroll":"Автопрокрутка","terminal.bookmarksOnly":"Закладки","terminal.clearFilters":"Сбросить фильтры","terminal.export":"Экспорт","terminal.exportJsonl":"Экспорт JSONL","terminal.exportJson":"Экспорт JSON","terminal.exportCsv":"Экспорт CSV","terminal.exportLog":"Экспорт .log","terminal.bufferedNotice":"Накоплено {count} новых записей на паузе","terminal.showingCount":"Показано {shown} из {total}","terminal.emptyTitle":"Подходящих записей нет","terminal.emptyHint":"Измените фильтры, выберите другую категорию или запустите симуляцию.","terminal.simulatedBadge":"СИМ","terminal.bookmarkAdd":"В закладки","terminal.bookmarkRemove":"Убрать закладку","terminal.colTime":"Время","terminal.colLevel":"Уровень","terminal.colService":"Сервис","terminal.colMessage":"Сообщение","terminal.colTrace":"Трейс","terminal.clearSimulated":"Очистить симуляцию","terminal.fileFilterActive":"Файл: {file}","traces.title":"Коррелированные трейсы","traces.subtitle":"Хронология межсервисных запросов по request_id через HTTPS mTLS и NATS JetStream.","traces.listTitle":"Зафиксированные потоки","traces.detailTitle":"Таймлайн трейса","traces.emptyList":"Трейсы ещё не зафиксированы. Выполните операцию или запустите сценарий симуляции.","traces.selectHint":"Выберите трейс в списке, чтобы увидеть его шаги и связанные логи.","traces.duration":"Общая длительность","traces.hopsCount":"{count} шагов","traces.status":"Статус","traces.outcome":"Результат","traces.currentNode":"Последний узел","traces.timelineTitle":"Детализация по этапам","traces.relatedLogsTitle":"Связанные логи","traces.openLogs":"Открыть в терминале","traces.replayInPipeline":"Воспроизвести на схеме","traces.startedAt":"Начало","traces.updatedAt":"Обновлено","traces.flowKind":"Сценарий","traces.noRelatedLogs":"Для этого трейса записи логов не найдены.","settings.title":"Настройки","settings.subtitle":"Управление сбором логов, уровнем детализации и зарегистрированными парсерами.","settings.captureTitle":"Сбор логов в реальном времени","settings.captureDesc":"Включение и приостановка чтения файлов из out/ и трансляции SSE.","settings.captureEnabled":"Сбор активен","settings.captureDisabled":"Сбор на паузе","settings.logLevelTitle":"Уровень детализации логов","settings.logLevelDesc":"Записывает out/logs/.log-level для локальных сервисов и/или контейнеров Docker.","settings.scopeBoth":"Локально + Docker","settings.scopeLocal":"Только локально","settings.scopeDocker":"Только Docker","settings.localLevel":"Локальный уровень","settings.dockerLevel":"Уровень Docker","settings.sourceLabel":"Источник: {source}","settings.applyLevel":"Применить уровень","settings.filesTitle":"Обнаруженные файлы","settings.filesDesc":"Файлы, отслеживаемые сейчас в каталоге out/.","settings.filesEmpty":"Файлы логов и отчётов в каталоге out/ пока не обнаружены.","settings.filePath":"Путь","settings.fileCategory":"Категория","settings.fileService":"Сервис","settings.fileSize":"Размер","settings.fileLines":"Строк","settings.fileAction":"Действие","settings.openFile":"Открыть","settings.parsersTitle":"Зарегистрированные парсеры","settings.parsersDesc":"Активные парсеры структурированных JSONL и текстовых протоколов.","settings.outDirLabel":"Каталог вывода","settings.simulatorTitle":"Симулятор потоков","settings.simulatorDesc":"Генерация тестовых сценариев FacePay без изменения реальных файлов логов.","settings.clearSimulated":"Очистить симулированные","drawer.title":"Инспектор записи лога","drawer.close":"Закрыть","drawer.copyJson":"Копировать JSON","drawer.copied":"Скопировано","drawer.filterByTrace":"Фильтр по трейсу","drawer.filterByService":"Фильтр по сервису","drawer.filterByFile":"Фильтр по файлу","drawer.bookmark":"В закладки","drawer.bookmarked":"В закладках","drawer.metadata":"Метаданные","drawer.fields":"Структурированные поля","drawer.noFields":"Дополнительных структурированных полей нет.","drawer.rawJson":"Нормализованный JSON","drawer.fieldTimestamp":"Время","drawer.fieldLevel":"Уровень","drawer.fieldCategory":"Категория","drawer.fieldService":"Сервис","drawer.fieldNode":"Узел конвейера","drawer.fieldTarget":"Модуль","drawer.fieldRequestId":"Request ID","drawer.fieldSpan":"Span","drawer.fieldDuration":"Длительность","drawer.fieldDecision":"Решение","drawer.fieldOutcome":"Итог","drawer.fieldFile":"Файл и строка","drawer.fieldFormat":"Формат парсера","toast.simulationStarted":"Запущена симуляция {scenario} ({count} записей, {requestId})","toast.simulationCleared":"Все симулированные записи очищены","toast.simulationError":"Ошибка симуляции: {message}","toast.logLevelUpdated":"Уровень логов обновлён (локально: {local}, docker: {docker})","toast.logLevelError":"Не удалось обновить уровень логов: {message}","toast.runtimeToggledOn":"Сбор логов возобновлён","toast.runtimeToggledOff":"Сбор логов приостановлен","toast.runtimeToggleError":"Не удалось переключить сбор: {message}","toast.copiedJson":"JSON записи скопирован в буфер обмена","toast.copyFailed":"Не удалось скопировать в буфер обмена","toast.streamReconnected":"Подключён поток SSE","toast.streamFallbackPolling":"SSE отключён — используется фоновый опрос","toast.apiError":"Ошибка API: {message}","node.androidPos.title":"Android POS","node.androidPos.subtitle":"CameraX, BestShot и проверка улыбкой","node.gateway.title":"HTTPS Шлюз","node.gateway.subtitle":"mTLS, защита от повторов и лимиты","node.nats.title":"NATS JetStream","node.nats.subtitle":"Protobuf RPC и шина событий","node.biometricWorker.title":"Биометрический воркер","node.biometricWorker.subtitle":"MiniFASNet Liveness и SFace 128-D","node.identityService.title":"Сервис идентификации","node.identityService.subtitle":"Регистрация и поиск 1:N по порогам","node.storage.title":"Qdrant и Postgres","node.storage.subtitle":"Векторы лиц и реляционная БД","node.paymentAdapter.title":"Платёжный адаптер","node.paymentAdapter.subtitle":"Оплата, отмена и симулятор банка","node.auditService.title":"Сервис аудита","node.auditService.subtitle":"Цепочка решений с SHA-256","category.all":"Все","category.services":"Сервисы","category.docker":"Docker","category.android":"Android","category.xtask":"xtask","category.stand":"Стенд","category.tests":"Тесты","category.reports":"Отчёты","scenario.happyPayment":"Успешная оплата","scenario.spoofBlocked":"Блокировка спуфа","scenario.enrollment":"Регистрация лица","scenario.bankDecline":"Отказ банка","scenario.clear":"Очистить симуляцию","level.off":"Выкл","level.offDesc":"Отключить запись подробных файлов логов.","level.important":"Важное","level.importantDesc":"Сбалансированная телеметрия INFO/WARN/ERROR.","level.all":"Все (Debug/Trace)","level.allDesc":"Полная диагностическая трассировка всех сервисов и спанов.","services.title":"Состояние микросервисов","services.subtitle":"Статус, задержки и объём событий по всем 8 этапам конвейера FacePay POS.","files.title":"Обнаруженные файлы","files.subtitle":"Поиск, просмотр и экспорт всех файлов логов и отчётов в каталоге out/.","files.searchPlaceholder":"Фильтр файлов по пути, сервису или категории...","files.allCategories":"Все категории","layout.closeTile":"Скрыть плитку","layout.restoreTiles":"Восстановить скрытые","layout.hiddenCount":"Скрыто: {count}","layout.widenTile":"Расширить плитку","layout.shrinkTile":"Обычная ширина","layout.dragToResize":"Потяните для изменения ширины (двойной клик — сброс)"},Se="facepay-log-terminal-locale",ke={en:be,ru:et,"es-UY":Ze},tt=new Set(Object.keys(be));class W{#e;#t=new Set;#s;constructor(e=new U,t){if(this.#e=e,t!==void 0)this.#s=t;else{const s=this.#e.read(Se);this.#s=s!==null&&qe(s)?s:Qe}this.#a()}get locale(){return this.#s}static isTranslationKey(e){return tt.has(e)}static getDictionary(e){return ke[e]}setLocale(e){if(this.#s!==e){this.#s=e,this.#e.write(Se,e),this.#a();for(const t of[...this.#t])t(e)}}t(e,t){const s=ke[this.#s][e]??be[e];return t===void 0?s:s.replace(/\{(\w+)\}/g,(i,a)=>{const n=t[a];return n===void 0?i:String(n)})}subscribe(e){return this.#t.add(e),()=>{this.#t.delete(e)}}#a(){typeof document<"u"&&document.documentElement!==null&&(document.documentElement.lang=this.#s)}}class st extends S{#e;constructor(e,t){super(e),this.#e=t}onMount(){this.own(this.#e.subscribe(()=>{this.translate()})),this.translate()}translate(e=this.root){for(const t of R("[data-i18n]",e)){const s=t.dataset.i18n;s!==void 0&&W.isTranslationKey(s)&&(t.textContent=this.#e.t(s))}for(const t of R("[data-i18n-placeholder]",e)){const s=t.dataset.i18nPlaceholder;s!==void 0&&W.isTranslationKey(s)&&t.setAttribute("placeholder",this.#e.t(s))}for(const t of R("[data-i18n-title]",e)){const s=t.dataset.i18nTitle;if(s!==void 0&&W.isTranslationKey(s)){const i=this.#e.t(s);t.setAttribute("title",i),t.hasAttribute("data-i18n-aria-label")||t.setAttribute("aria-label",i)}}for(const t of R("[data-i18n-aria-label]",e)){const s=t.dataset.i18nAriaLabel;s!==void 0&&W.isTranslationKey(s)&&t.setAttribute("aria-label",this.#e.t(s))}}}const J=["services","docker","android","xtask","stand","tests","reports"],it=["TRACE","DEBUG","INFO","WARN","ERROR"],at=/^\/(.+)\/([gimsuy]*)$/;function rt(r){const e=r.trim();if(e.length===0)return null;const t=at.exec(e);if(t!==null){const i=t[1],a=t[2]??"";if(i!==void 0){const n=a.replace(/g/g,"")||"i";try{const l=new RegExp(i,n);return c=>l.test(c)}catch{const l=e.toLowerCase();return c=>c.toLowerCase().includes(l)}}}const s=e.toLowerCase();return i=>i.toLowerCase().includes(s)}function nt(r){const e=[];for(const[t,s]of Object.entries(r.fields))e.push(`${t}=${s}`);return[r.message,r.service,r.node,r.target,r.request_id??"",r.span??"",r.decision??"",r.outcome??"",r.file_path,...e].join(" ")}function ot(r,e){const t=r.service.toLowerCase(),s=r.node.toLowerCase();return e==="storage"?s==="qdrant"||s==="postgres"||s==="storage"||t.includes("qdrant")||t.includes("postgres")||t.includes("storage"):t===e||s===e||t.includes(e)||s.includes(e)}class F{static severityRank(e){switch(e.trim().toUpperCase()){case"TRACE":case"VERBOSE":case"V":return 0;case"DEBUG":case"DBG":case"D":return 1;case"WARN":case"WARNING":case"W":return 3;case"ERROR":case"ERR":case"FATAL":case"FAIL":case"FAILED":case"E":return 4;default:return 2}}static severityCssModifier(e){const t=F.severityRank(e);return t>=4?"error":t===3?"warn":t===1?"debug":t===0?"trace":"info"}static filter(e,t,s){const i=t.service.trim().toLowerCase(),a=i.length>0&&i!=="all",n=t.level==="ALL"?-1:F.severityRank(t.level),l=t.requestId.trim().toLowerCase(),c=t.file.trim().toLowerCase(),u=rt(t.search),d=[];for(const p of e)t.category!=="all"&&p.category!==t.category||a&&!ot(p,i)||n>=0&&F.severityRank(p.level)<n||l.length>0&&!(p.request_id?.toLowerCase()??"").includes(l)||c.length>0&&!p.file_path.toLowerCase().includes(c)||t.bookmarksOnly&&!s.has(p.id)||u!==null&&!u(nt(p))||d.push(p);return d}}const lt={smartphone:"i-smartphone",shield:"i-shield",share:"i-radio",scan:"i-cpu",users:"i-layers",database:"i-database","credit-card":"i-credit-card",lock:"i-file-check"};function g(r,e="icon--sm"){return`<svg class="icon ${e}" aria-hidden="true" focusable="false"><use href="#${v(r)}"></use></svg>`}function Be(r){return lt[r]??"i-cpu"}function ve(r){switch(r){case"error":return"live-dot live-dot--error";case"warn":return"live-dot live-dot--warn";case"ok":return"live-dot";case"idle":return"live-dot live-dot--idle"}}function te(r,e){const t=`${r} ${e??""}`.toLowerCase();return t.includes("error")||t.includes("fail")||t.includes("spoof")||t.includes("decline")||t.includes("reject")||t.includes("blocked")?"badge badge--error":t.includes("warn")||t.includes("ambiguous")||t.includes("pending")?"badge badge--warn":t.includes("ok")||t.includes("approved")||t.includes("matched")||t.includes("enrolled")||t.includes("complete")||t.includes("success")?"badge badge--ok":"badge badge--info"}function He(r){switch(r){case"happy_payment":return"scenario.happyPayment";case"spoof_blocked":return"scenario.spoofBlocked";case"enrollment":return"scenario.enrollment";case"bank_decline":return"scenario.bankDecline";case"clear":return"scenario.clear"}}function ge(r){return r===null||!Number.isFinite(r)?"—":`${Math.round(r)} ms`}function we(r){return r instanceof Error&&r.message.trim().length>0?r.message:String(r)}function ct(r,e){const t=e?.trim()??"";if(t.length<2||t.startsWith("/"))return o(r);const s=r.toLowerCase(),i=t.toLowerCase(),a=[];let n=0;for(;n<r.length;){const l=s.indexOf(i,n);if(l===-1){a.push(o(r.slice(n)));break}l>n&&a.push(o(r.slice(n,l))),a.push(`<mark class="log-row__hl">${o(r.slice(l,l+t.length))}</mark>`),n=l+t.length}return a.join("")}function Ve(r,e){const t=F.severityCssModifier(r.level),s=e.selected?" is-selected":"",i=e.bookmarked?" is-bookmarked":"",a=e.bookmarked?e.i18n.t("terminal.bookmarkRemove"):e.i18n.t("terminal.bookmarkAdd"),n=r.request_id!==null&&r.request_id.trim().length>0?`<button type="button" class="log-row__req" data-action="open-trace" data-request-id="${v(r.request_id)}" title="${v(r.request_id)}">${o(r.request_id)}</button>`:'<span class="log-row__req log-row__req--empty">—</span>',l=Object.entries(r.fields),c=[];r.simulated&&c.push(`<span class="badge badge--gold">${o(e.i18n.t("terminal.simulatedBadge"))}</span>`),r.duration_ms!==null&&c.push(`<span class="log-field-chip"><span class="log-field-chip__key">ms</span><span class="log-field-chip__val">${o(String(Math.round(r.duration_ms)))}</span></span>`),r.decision!==null&&r.decision.length>0&&c.push(`<span class="log-field-chip"><span class="log-field-chip__key">decision</span><span class="log-field-chip__val">${o(r.decision)}</span></span>`),r.outcome!==null&&r.outcome.length>0&&c.push(`<span class="log-field-chip"><span class="log-field-chip__key">outcome</span><span class="log-field-chip__val">${o(r.outcome)}</span></span>`);for(const[d,p]of l.slice(0,8))c.push(`<span class="log-field-chip"><span class="log-field-chip__key">${o(d)}=</span><span class="log-field-chip__val">${o(p)}</span></span>`);const u=c.length>0?`<div class="log-row__fields">${c.join("")}</div>`:"";return`
    <div class="log-row log-row--${t}${s}" data-action="inspect-log" data-log-id="${r.id}" role="listitem">
      <button
        type="button"
        class="log-row__star${i}"
        data-action="toggle-bookmark"
        data-log-id="${r.id}"
        aria-label="${v(a)}"
        title="${v(a)}"
      >${g("i-star","icon--sm")}</button>
      <span class="log-row__ts">${o(se(r.timestamp))}</span>
      <span class="log-row__level log-row__level--${t}">${o(r.level.toUpperCase())}</span>
      <span class="log-row__service" title="${v(r.service)}">${o(r.service)}</span>
      ${n}
      <div class="log-row__body">
        <div class="log-row__msg">${ct(r.message,e.searchHighlight)}</div>
        ${u}
      </div>
    </div>
  `}function dt(r){return r==="all"||J.includes(r)}function ut(r){switch(r){case"all":return"files.allCategories";case"services":return"category.services";case"docker":return"category.docker";case"android":return"category.android";case"xtask":return"category.xtask";case"stand":return"category.stand";case"tests":return"category.tests";case"reports":return"category.reports"}}class pt extends S{#e;#t="all";#s="";#a=null;#i=null;#r=null;#o=null;#n=null;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"input",t=>{const s=t.target;s instanceof HTMLInputElement&&s.dataset.role==="files-search"&&(this.#s=s.value,this.#c())}),this.on(this.root,"click",t=>{const i=(t.target instanceof Element?t.target:null)?.closest("[data-action]");if(i==null)return;switch(i.dataset.action){case"set-category":{const n=i.dataset.category;n!==void 0&&dt(n)&&(this.#t=n,this.#c());break}case"open-file":{const n=i.dataset.filePath;n!==void 0&&n.length>0&&this.#e.store.openFileInTerminal(n);break}case"export-file":{t.stopPropagation();const n=i.dataset.filePath;n!==void 0&&n.length>0&&this.#d(n);break}case"refresh-all":this.#e.stream.refreshAll();break}});const e=()=>{this.#e.store.get("activeView")==="files"&&this.#c()};this.own(this.#e.store.subscribe("activeView",e)),this.own(this.#e.store.subscribe("files",e)),this.own(this.#e.store.subscribe("outDirectory",e)),this.own(this.#e.i18n.subscribe(()=>{this.#l(),this.#c()})),this.#l(),this.#c()}#l(){const{i18n:e,store:t}=this.#e,s=t.get("outDirectory");this.root.innerHTML=`
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${o(e.t("files.title"))}</h1>
          <p class="view-header__subtitle">${o(e.t("files.subtitle"))}</p>
        </div>
        <div class="view-header__actions">
          <button type="button" class="btn btn--sm" data-action="refresh-all">
            ${g("i-refresh","icon--sm")}
            <span>${o(e.t("topbar.refresh"))}</span>
          </button>
        </div>
      </header>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow" data-role="files-outdir">${o(s)}</span>
            <h2 class="panel__title">${o(e.t("files.title"))}</h2>
          </div>
          <span class="badge badge--neutral" data-role="files-count"></span>
        </div>

        <div class="terminal-filters">
          <div class="flex-row flex-wrap gap-2" data-role="category-pills" role="group" aria-label="${v(e.t("files.allCategories"))}"></div>
          <div class="filter-search-wrap">
            <span class="filter-search-wrap__icon">${g("i-search","icon--sm")}</span>
            <input
              type="search"
              class="filter-search"
              data-role="files-search"
              placeholder="${v(e.t("files.searchPlaceholder"))}"
              value="${v(this.#s)}"
              autocomplete="off"
              spellcheck="false"
            />
          </div>
        </div>

        <div class="panel__body panel__body--flush" data-role="files-body"></div>
      </section>
    `,this.#a=m("[data-role='category-pills']",this.root),this.#i=m("[data-role='files-count']",this.root),this.#r=m("[data-role='files-outdir']",this.root),this.#o=m("[data-role='files-body']",this.root),this.#n=m("[data-role='files-search']",this.root),this.#n!==null&&(this.#n.value=this.#s)}#c(){const{store:e,i18n:t}=this.#e,s=e.get("files"),i=e.get("outDirectory");this.#r!==null&&(this.#r.textContent=i);const a=new Map;a.set("all",s.length);for(const l of J)a.set(l,0);for(const l of s)a.set(l.category,(a.get(l.category)??0)+1);if(this.#a!==null){const l=["all",...J];this.#a.innerHTML=l.map(c=>{const u=a.get(c)??0,d=this.#t===c;return`
            <button
              type="button"
              class="btn btn--sm${d?" is-active":""}"
              data-action="set-category"
              data-category="${v(c)}"
              aria-pressed="${d?"true":"false"}"
            >
              <span>${o(t.t(ut(c)))}</span>
              <span class="tab-btn__count">${u}</span>
            </button>
          `}).join("")}const n=this.#p(s);if(this.#i!==null&&(this.#i.textContent=t.t("overview.filesCount",{count:n.length})),this.#o!==null){if(n.length===0){this.#o.innerHTML=`
        <div class="empty-state">
          <span class="empty-state__icon">${g("i-folder","icon--md")}</span>
          <p class="empty-state__text">${o(t.t("settings.filesEmpty"))}</p>
        </div>
      `;return}this.#o.innerHTML=`
      <div class="files-table-wrap">
        <table class="files-table">
          <thead>
            <tr>
              <th>${o(t.t("settings.filePath"))}</th>
              <th>${o(t.t("settings.fileCategory"))}</th>
              <th>${o(t.t("settings.fileService"))}</th>
              <th>${o(t.t("settings.fileLines"))}</th>
              <th>${o(t.t("settings.fileSize"))}</th>
              <th>${o(t.t("traces.updatedAt"))}</th>
              <th>${o(t.t("settings.fileAction"))}</th>
            </tr>
          </thead>
          <tbody>
            ${n.map(l=>`
                  <tr data-action="open-file" data-file-path="${v(l.relative_path)}">
                    <td class="file-path">${o(l.relative_path)}</td>
                    <td><span class="badge badge--info">${o(l.category)}</span></td>
                    <td class="text-mono">${o(l.service)}</td>
                    <td class="text-mono">${l.line_count}</td>
                    <td class="text-mono">${o(Ye(l.size_bytes))}</td>
                    <td class="text-mono">${o(se(l.modified_at))}</td>
                    <td>
                      <div class="flex-row gap-2">
                        <button
                          type="button"
                          class="btn btn--sm btn--ghost"
                          data-action="open-file"
                          data-file-path="${v(l.relative_path)}"
                        >
                          <span>${o(t.t("settings.openFile"))}</span>
                          ${g("i-arrow-right","icon--sm")}
                        </button>
                        <button
                          type="button"
                          class="btn btn--sm"
                          data-action="export-file"
                          data-file-path="${v(l.relative_path)}"
                          title="${v(t.t("terminal.exportJsonl"))}"
                        >
                          ${g("i-download","icon--sm")}
                          <span>${o(t.t("terminal.export"))}</span>
                        </button>
                      </div>
                    </td>
                  </tr>
                `).join("")}
          </tbody>
        </table>
      </div>
    `}}#p(e){const t=this.#s.trim().toLowerCase();return e.filter(s=>this.#t!=="all"&&s.category!==this.#t?!1:t.length===0?!0:`${s.relative_path} ${s.service} ${s.category}`.toLowerCase().includes(t))}#d(e){const t={id:"file-export",title:e,category:"all",service:"",level:"ALL",search:"",requestId:"",file:e,paused:!1,autoScroll:!1,bookmarksOnly:!1,bufferedCount:0},s=e.replace(/[^a-zA-Z0-9._-]+/g,"_"),i=this.#e.api.buildExportUrl("jsonl",t),a=document.createElement("a");a.href=i,a.download=`${s}.jsonl`,a.rel="noopener noreferrer",document.body.appendChild(a),a.click(),a.remove()}}const ht=new Set(["overview","services","pipeline","terminal","traces","files","settings"]),mt={overview:"nav.overview",services:"nav.services",pipeline:"nav.pipeline",terminal:"nav.terminal",traces:"nav.traces",files:"nav.files",settings:"nav.settings"};function Le(r){return ht.has(r)}class z extends S{#e;#t=[];#s=null;#a=null;#i=null;#r=null;constructor(e,t){super(e),this.#e=t}onMount(){this.#t=R("[data-nav-view]",this.root),this.#s=m(".sidebar__heading",this.root),this.#a=m("#nav-badge-errors",this.root),this.#i=m("#nav-badge-traces",this.root),this.#r=m("#nav-badge-files",this.root),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-nav-view]");if(s==null)return;const i=s.dataset.navView;i!==void 0&&Le(i)&&this.#e.store.setActiveView(i)}),this.own(this.#e.store.subscribe("activeView",()=>this.#o())),this.own(this.#e.store.subscribe("errorCount",()=>this.#n())),this.own(this.#e.store.subscribe("traces",()=>this.#n())),this.own(this.#e.store.subscribe("files",()=>this.#n())),this.own(this.#e.i18n.subscribe(()=>this.#l())),this.#o(),this.#n(),this.#l()}#o(){const e=this.#e.store.get("activeView");for(const t of this.#t){const s=t.dataset.navView===e;t.classList.toggle("is-active",s),s?t.setAttribute("aria-current","page"):t.removeAttribute("aria-current")}}#n(){const e=this.#e.store.get("errorCount"),t=this.#e.store.get("traces").length,s=this.#e.store.get("files").length;z.#c(this.#a,e),z.#c(this.#i,t),z.#c(this.#r,s)}#l(){this.#s!==null&&(this.#s.textContent=this.#e.i18n.t("nav.sectionWorkspace"));for(const e of this.#t){const t=e.dataset.navView;if(t===void 0||!Le(t))continue;const s=mt[t];e.setAttribute("title",this.#e.i18n.t(s))}}static#c(e,t){e!==null&&(t>0?(e.textContent=t>999?"999+":String(t),e.classList.remove("is-empty")):(e.textContent="",e.classList.add("is-empty")))}}async function je(r,e){try{if(e==="clear")return await r.api.clearSimulation(r.signal),r.store.clearSimulatedEntries(),await r.stream.refreshAll(),r.toast.show(r.i18n.t("toast.simulationCleared"),"info"),null;const t=await r.api.simulate(e,r.signal);await r.stream.refreshAll(),t.request_id.length>0&&(r.store.set("selectedTraceId",t.request_id),r.bus.emit("simulation:triggered",{scenario:e,requestId:t.request_id}));const s=r.i18n.t(He(e));return r.toast.show(r.i18n.t("toast.simulationStarted",{scenario:s,count:t.entries_generated,requestId:t.request_id}),"ok"),t.request_id}catch(t){return r.toast.show(r.i18n.t("toast.simulationError",{message:we(t)}),"error"),null}}async function We(r){const e=!r.store.get("runtimeEnabled");try{const t=await r.api.setRuntimeEnabled(e,r.signal);r.store.setRuntimeEnabled(t.enabled),r.toast.show(r.i18n.t(t.enabled?"toast.runtimeToggledOn":"toast.runtimeToggledOff"),t.enabled?"ok":"warn"),await r.stream.refreshAll()}catch(t){r.toast.show(r.i18n.t("toast.runtimeToggleError",{message:we(t)}),"error")}}class vt extends S{#e;#t=null;#s=null;#a=null;#i=null;#r=null;#o=null;#n=null;#l=null;#c=null;#p=[];#d=!1;constructor(e,t){super(e),this.#e=t}onMount(){this.#t=m("#conn-badge",this.root),this.#s=this.#t?.querySelector(".live-dot")??null,this.#a=m("#conn-text",this.root),this.#i=m("#btn-runtime",this.root),this.#r=m("#runtime-label",this.root),this.#o=m("#btn-theme",this.root),this.#n=this.root.querySelector("#theme-icon-use"),this.#l=m("#theme-label",this.root),this.#c=m(".brand__sub",this.root),this.#p=R("[data-lang]",this.root),this.#i!==null&&this.on(this.#i,"click",()=>{this.#u()}),this.#o!==null&&this.on(this.#o,"click",()=>{this.#e.theme.toggle()}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-lang]");if(s==null)return;const i=s.dataset.lang;i!==void 0&&qe(i)&&this.#e.i18n.setLocale(i)}),this.own(this.#e.store.subscribe("connection",()=>this.#v())),this.own(this.#e.store.subscribe("runtimeEnabled",()=>this.#w())),this.own(this.#e.theme.subscribe(()=>this.#g())),this.own(this.#e.i18n.subscribe(()=>{this.#h()})),this.#h()}async#u(){if(!this.#d){this.#d=!0,this.#i!==null&&(this.#i.disabled=!0);try{await We(this.#e)}finally{this.#d=!1,this.#i!==null&&(this.#i.disabled=!1)}}}#h(){this.#m(),this.#v(),this.#w(),this.#g(),this.#f()}#m(){this.#c!==null&&(this.#c.textContent=this.#e.i18n.t("nav.brandSubtitle"))}#v(){const e=this.#e.store.get("connection");if(this.#t!==null&&(this.#t.classList.toggle("is-live",e==="live"),this.#t.classList.toggle("is-paused",e==="paused"||e==="polling"),this.#t.classList.toggle("is-error",e==="offline")),this.#s!==null&&(this.#s.className=e==="live"?"live-dot":e==="offline"?"live-dot live-dot--error":e==="paused"?"live-dot live-dot--idle":"live-dot live-dot--warn"),this.#a!==null)switch(e){case"live":this.#a.textContent=this.#e.i18n.t("topbar.statusLive");break;case"polling":this.#a.textContent=this.#e.i18n.t("topbar.statusPolling");break;case"paused":this.#a.textContent=this.#e.i18n.t("topbar.statusPaused");break;case"offline":this.#a.textContent=this.#e.i18n.t("topbar.statusOffline");break}}#w(){const e=this.#e.store.get("runtimeEnabled");this.#i!==null&&(this.#i.classList.toggle("is-enabled",e),this.#i.classList.toggle("is-disabled",!e),this.#i.setAttribute("aria-pressed",e?"true":"false")),this.#r!==null&&(this.#r.textContent=this.#e.i18n.t(e?"topbar.runtimeOn":"topbar.runtimeOff"))}#g(){const e=this.#e.theme.theme==="dark";if(this.#n!==null&&this.#n.setAttribute("href",e?"#i-sun":"#i-moon"),this.#l!==null&&(this.#l.textContent=this.#e.i18n.t(e?"topbar.themeDark":"topbar.themeLight")),this.#o!==null){const t=this.#e.i18n.t("topbar.themeToggle");this.#o.setAttribute("aria-label",t),this.#o.setAttribute("title",t)}}#f(){const e=this.#e.i18n.locale;for(const t of this.#p){const s=t.dataset.lang===e;t.classList.toggle("is-active",s),t.setAttribute("aria-pressed",s?"true":"false")}}}const ze=22,Ke=78,Ee=2;function j(r){return Number.isFinite(r)?Math.round(Math.min(Ke,Math.max(ze,r))*10)/10:50}function V(r,e,t){const s=j(t);r.style.setProperty("--split-left",`${s}%`),e!==null&&e.setAttribute("aria-valuenow",String(Math.round(s)))}class ye{static attach(e,t,s,i,a){const n=e.querySelector("[data-split-gutter]"),l=s.getSplitRatio(t,i);if(V(e,n,l),n===null)return;n.setAttribute("role","separator"),n.setAttribute("aria-orientation","vertical"),n.setAttribute("aria-valuemin",String(ze)),n.setAttribute("aria-valuemax",String(Ke));let c=null;const u=()=>{c?.abort(),c=null,e.classList.remove("is-dragging"),n.classList.remove("is-dragging"),document.body?.classList.remove("is-resizing")};a.addEventListener("abort",u,{once:!0}),n.addEventListener("pointerdown",d=>{if(d.pointerType==="mouse"&&d.button!==0)return;d.preventDefault(),u();const p=new AbortController;c=p;try{n.setPointerCapture(d.pointerId)}catch{}e.classList.add("is-dragging"),n.classList.add("is-dragging"),document.body?.classList.add("is-resizing");let h=s.getSplitRatio(t,i);const b=y=>{const T=e.getBoundingClientRect();if(T.width<=0)return;const _=(y.clientX-T.left)/T.width*100;h=j(_),V(e,n,h)},f=y=>{try{n.hasPointerCapture(y.pointerId)&&n.releasePointerCapture(y.pointerId)}catch{}u(),s.setSplitRatio(t,h)};n.addEventListener("pointermove",b,{signal:p.signal}),n.addEventListener("pointerup",f,{signal:p.signal}),n.addEventListener("pointercancel",f,{signal:p.signal})},{signal:a}),n.addEventListener("dblclick",d=>{d.preventDefault();const p=j(i);V(e,n,p),s.setSplitRatio(t,p)},{signal:a}),n.addEventListener("keydown",d=>{const p=s.getSplitRatio(t,i);if(d.key==="ArrowLeft"){d.preventDefault();const h=j(p-Ee);V(e,n,h),s.setSplitRatio(t,h)}else if(d.key==="ArrowRight"){d.preventDefault();const h=j(p+Ee);V(e,n,h),s.setSplitRatio(t,h)}else if(d.key==="Home"){d.preventDefault();const h=j(i);V(e,n,h),s.setSplitRatio(t,h)}},{signal:a})}}function D(r,e){const t=e.t("layout.closeTile");return`
    <button
      type="button"
      class="tile-ctrl-btn tile-ctrl-btn--close"
      data-action="dismiss-tile"
      data-tile-id="${v(r)}"
      aria-label="${v(t)}"
      title="${v(t)}"
    >${g("i-x","icon--sm")}</button>
  `}function gt(r,e,t){const s=e.isWideTile(r),i=t.t(s?"layout.shrinkTile":"layout.widenTile");return`
    <button
      type="button"
      class="tile-ctrl-btn${s?" is-active":""}"
      data-action="toggle-wide-tile"
      data-tile-id="${v(r)}"
      aria-pressed="${s?"true":"false"}"
      aria-label="${v(i)}"
      title="${v(i)}"
    >${g(s?"i-minimize":"i-maximize","icon--sm")}</button>
  `}function Je(r,e,t,s){return`<div class="tile-controls">${s?.resizable===!0?gt(r,e,t):""}${D(r,t)}</div>`}function G(r,e,t){const s=e.hiddenCountForPrefix(r);return s<=0?"":`
    <div class="restore-bar" role="status" aria-live="polite">
      <div class="restore-bar__info">
        <span>${o(t.t("layout.hiddenCount",{count:s}))}</span>
      </div>
      <div class="restore-bar__actions">
        <button
          type="button"
          class="btn btn--sm btn--ghost"
          data-action="restore-tiles"
          data-restore-prefix="${v(r)}"
        >
          ${g("i-rotate-ccw","icon--sm")}
          <span>${o(t.t("layout.restoreTiles"))}</span>
        </button>
      </div>
    </div>
  `}function Ue(r){const e=r.t("layout.dragToResize");return`
    <div
      class="split-gutter"
      data-split-gutter
      role="separator"
      aria-orientation="vertical"
      aria-label="${v(e)}"
      title="${v(e)}"
      tabindex="0"
    ></div>
  `}function X(r,e,t){const s=r.dataset.action;if(s==="dismiss-tile"){e.stopPropagation();const i=r.dataset.tileId;return i!==void 0&&i.length>0&&t.dismissTile(i),!0}if(s==="toggle-wide-tile"){e.stopPropagation();const i=r.dataset.tileId;return i!==void 0&&i.length>0&&t.toggleWideTile(i),!0}if(s==="restore-tiles"){e.stopPropagation();const i=r.dataset.restorePrefix;return i!==void 0&&i.length>0&&t.restoreByPrefix(i),!0}return!1}const ft=10,bt=6,wt="overview:",ie="overview:panel-alerts",ae="overview:panel-flows",yt="overview-bottom";class _t extends S{#e;#t=!1;#s=null;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"click",t=>{const i=(t.target instanceof Element?t.target:null)?.closest("[data-action]");if(i==null||X(i,t,this.#e.layout))return;switch(i.dataset.action){case"simulate-happy":this.#a();break;case"open-terminal":this.#e.store.setActiveView("terminal");break;case"open-pipeline":this.#e.store.setActiveView("pipeline");break;case"open-traces":this.#e.store.setActiveView("traces");break;case"open-services":this.#e.store.setActiveView("services");break;case"inspect-log":{const n=i.dataset.logId,l=n!==void 0?Number(n):Number.NaN;Number.isFinite(l)&&this.#e.store.openLogInspector(l);break}case"open-trace":{const n=i.dataset.requestId;n!==void 0&&n.length>0&&this.#e.store.openTrace(n);break}}});const e=()=>{this.#e.store.get("activeView")==="overview"&&this.#i()};this.own(this.#e.store.subscribe("activeView",e)),this.own(this.#e.store.subscribe("entries",e)),this.own(this.#e.store.subscribe("traces",e)),this.own(this.#e.store.subscribe("files",e)),this.own(this.#e.store.subscribe("logLevel",e)),this.own(this.#e.store.subscribe("errorCount",e)),this.own(this.#e.store.subscribe("warnCount",e)),this.own(this.#e.layout.subscribe(e)),this.own(this.#e.i18n.subscribe(()=>this.#i())),this.#i()}onDestroy(){this.#s?.abort(),this.#s=null}async#a(){if(!this.#t){this.#t=!0,this.#i();try{await je(this.#e,"happy_payment")}finally{this.#t=!1,this.#i()}}}#i(){this.#s?.abort(),this.#s=null;const{store:e,i18n:t,layout:s}=this.#e,i=e.get("entries"),a=e.get("traces"),n=e.get("files"),l=e.get("logLevel"),c=e.get("errorCount"),u=e.get("warnCount"),d=e.get("outDirectory"),p=[];for(let w=i.length-1;w>=0&&p.length<ft;w-=1){const L=i[w];L!==void 0&&F.severityRank(L.level)>=3&&p.push(L)}const h=l.local===l.docker?l.local.toUpperCase():`${l.local.toUpperCase()} / ${l.docker.toUpperCase()}`,f=[{id:"overview:kpi-entries",tone:"teal",label:t.t("overview.kpiTotalEntries"),icon:"i-terminal",value:String(i.length),meta:t.t("overview.entriesCount",{count:i.length})},{id:"overview:kpi-traces",tone:"sky",label:t.t("overview.kpiActiveTraces"),icon:"i-activity",value:String(a.length),meta:t.t("overview.recentTracesTitle")},{id:"overview:kpi-errors",tone:"rose",label:t.t("overview.kpiErrors"),icon:"i-alert-triangle",value:String(c),meta:t.t("topbar.errors")},{id:"overview:kpi-warnings",tone:"amber",label:t.t("overview.kpiWarnings"),icon:"i-alert-triangle",value:String(u),meta:t.t("topbar.warnings")},{id:"overview:kpi-files",tone:"teal",label:t.t("overview.kpiFiles"),icon:"i-folder",value:String(n.length),meta:t.t("overview.filesCount",{count:n.length})},{id:"overview:kpi-level",tone:"sky",label:t.t("overview.kpiLogLevel"),icon:"i-sliders",value:l.local.toUpperCase(),meta:`${t.t("settings.dockerLevel")}: ${l.docker.toUpperCase()}`}].filter(w=>!s.isDismissed(w.id)),y=f.length===0?"":`
          <section class="grid-kpis" aria-label="KPI summary">
            ${f.map(w=>{const L=s.isWideTile(w.id)?" tile-wide":"";return`
                  <article class="kpi-card kpi-card--${w.tone} tile${L}" data-tile-id="${v(w.id)}">
                    <div class="kpi-card__head">
                      <span class="kpi-card__label">${o(w.label)}</span>
                      <div class="flex-row gap-2">
                        <span class="kpi-card__icon">${g(w.icon,"icon--sm")}</span>
                        ${Je(w.id,s,t,{resizable:!0})}
                      </div>
                    </div>
                    <div class="kpi-card__value">${o(w.value)}</div>
                    <div class="kpi-card__foot">
                      <span class="kpi-card__meta">${o(w.meta)}</span>
                    </div>
                  </article>
                `}).join("")}
          </section>
        `,T=p.length===0?`
          <div class="empty-state">
            <span class="empty-state__icon">${g("i-check-circle","icon--md")}</span>
            <p class="empty-state__title">${o(t.t("terminal.emptyTitle"))}</p>
          </div>
        `:`
          <div class="alert-list">
            ${p.map(w=>{const L=F.severityRank(w.level)>=4,B=L?"alert-row--error":"alert-row--warn",H=L?"badge--error":"badge--warn";return`
                  <div
                    class="alert-row ${B}"
                    data-action="inspect-log"
                    data-log-id="${w.id}"
                    role="button"
                    tabindex="0"
                  >
                    <div class="alert-row__main">
                      <div class="alert-row__meta">
                        <span class="badge ${H}">${o(w.level.toUpperCase())}</span>
                        <span>${o(se(w.timestamp))}</span>
                        <span>${o(w.service)}</span>
                        ${w.request_id!==null?`<span class="text-accent">${o(w.request_id)}</span>`:""}
                      </div>
                      <div class="alert-row__msg">${o(w.message)}</div>
                    </div>
                  </div>
                `}).join("")}
          </div>
        `,_=a.length===0?`
          <div class="empty-state">
            <span class="empty-state__icon">${g("i-activity","icon--md")}</span>
            <p class="empty-state__text">${o(t.t("overview.recentTracesEmpty"))}</p>
          </div>
        `:`
          <div class="recent-flows-grid">
            ${a.slice(0,bt).map(w=>{const L=te(w.status,w.outcome),B=w.outcome??w.status;return`
                  <div
                    class="flow-card tile tile--interactive"
                    data-action="open-trace"
                    data-request-id="${v(w.request_id)}"
                    role="button"
                    tabindex="0"
                  >
                    <div class="flow-card__head">
                      <span class="flow-card__id">${o(w.request_id)}</span>
                      <span class="${L}">${o(B)}</span>
                    </div>
                    <div class="flow-card__summary">${o(w.flow_kind)} · ${o(w.current_node)}</div>
                    <div class="flow-card__meta">
                      <span>${o(t.t("traces.hopsCount",{count:w.hops.length}))}</span>
                      <span>${Math.round(w.total_duration_ms)} ms</span>
                    </div>
                  </div>
                `}).join("")}
          </div>
        `,$=!s.isDismissed(ie),k=!s.isDismissed(ae),N=`
      <section class="panel" data-tile-id="${v(ie)}">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${o(t.t("topbar.warnings"))} / ${o(t.t("topbar.errors"))}</span>
            <h2 class="panel__title">${o(t.t("topbar.warnings"))} &amp; ${o(t.t("topbar.errors"))}</h2>
          </div>
          <div class="panel__actions">
            <button type="button" class="btn btn--sm btn--ghost" data-action="open-terminal">
              <span>${o(t.t("overview.openInTerminal"))}</span>
              ${g("i-arrow-right","icon--sm")}
            </button>
            ${D(ie,t)}
          </div>
        </div>
        <div class="panel__body panel__body--flush">${T}</div>
      </section>
    `,I=`
      <section class="panel" data-tile-id="${v(ae)}">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${o(t.t("traces.listTitle"))}</span>
            <h2 class="panel__title">${o(t.t("overview.recentTracesTitle"))}</h2>
          </div>
          <div class="panel__actions">
            <button type="button" class="btn btn--sm btn--ghost" data-action="open-traces">
              <span>${o(t.t("overview.viewAllTraces"))}</span>
              ${g("i-arrow-right","icon--sm")}
            </button>
            ${D(ae,t)}
          </div>
        </div>
        <div class="panel__body">${_}</div>
      </section>
    `;let M="";$&&k?M=`
        <div class="split-resizable" data-role="overview-split">
          ${N}
          ${Ue(t)}
          ${I}
        </div>
      `:$?M=N:k&&(M=I),this.root.innerHTML=`
      <header class="overview-hero">
        <div class="overview-hero__copy">
          <h1 class="overview-hero__title">${o(t.t("overview.title"))}</h1>
          <p class="overview-hero__desc">${o(t.t("overview.subtitle"))}</p>
          <div class="overview-hero__meta">
            <span class="badge badge--info">${o(t.t("settings.outDirLabel"))}: ${o(d)}</span>
            <span class="badge badge--neutral">${o(t.t("overview.kpiLogLevel"))}: ${o(h)}</span>
          </div>
        </div>
        <div class="overview-hero__actions">
          <button type="button" class="btn btn--gold" data-action="simulate-happy" ${this.#t?"disabled":""}>
            ${g("i-zap","icon--sm")}
            <span>${o(t.t("nav.quickSimulate"))}</span>
          </button>
          <button type="button" class="btn btn--primary" data-action="open-terminal">
            ${g("i-terminal","icon--sm")}
            <span>${o(t.t("overview.openInTerminal"))}</span>
          </button>
          <button type="button" class="btn" data-action="open-pipeline">
            ${g("i-git-branch","icon--sm")}
            <span>${o(t.t("overview.viewPipeline"))}</span>
          </button>
        </div>
      </header>

      ${G(wt,s,t)}
      ${y}
      ${M}
    `;const C=m("[data-role='overview-split']",this.root);C!==null&&(this.#s=new AbortController,ye.attach(C,yt,s,50,this.#s.signal))}}const x=[{id:"android-pos",step:"01",icon:"smartphone",row:1,col:1,titleKey:"node.androidPos.title",subtitleKey:"node.androidPos.subtitle",filterService:"android-pos"},{id:"gateway",step:"02",icon:"shield",row:1,col:2,titleKey:"node.gateway.title",subtitleKey:"node.gateway.subtitle",filterService:"gateway"},{id:"nats",step:"03",icon:"share",row:1,col:3,titleKey:"node.nats.title",subtitleKey:"node.nats.subtitle",filterService:"nats"},{id:"biometric-worker",step:"04",icon:"scan",row:1,col:4,titleKey:"node.biometricWorker.title",subtitleKey:"node.biometricWorker.subtitle",filterService:"biometric-worker"},{id:"identity-service",step:"05",icon:"users",row:2,col:4,titleKey:"node.identityService.title",subtitleKey:"node.identityService.subtitle",filterService:"identity-service"},{id:"storage",step:"06",icon:"database",row:2,col:3,titleKey:"node.storage.title",subtitleKey:"node.storage.subtitle",filterService:"storage"},{id:"payment-adapter",step:"07",icon:"credit-card",row:2,col:2,titleKey:"node.paymentAdapter.title",subtitleKey:"node.paymentAdapter.subtitle",filterService:"payment-adapter"},{id:"audit-service",step:"08",icon:"lock",row:2,col:1,titleKey:"node.auditService.title",subtitleKey:"node.auditService.subtitle",filterService:"audit-service"}],q=[{id:"android-pos->gateway",from:"android-pos",to:"gateway",protocol:"HTTPS mTLS"},{id:"gateway->nats",from:"gateway",to:"nats",protocol:"Protobuf"},{id:"nats->biometric-worker",from:"nats",to:"biometric-worker",protocol:"Extract"},{id:"biometric-worker->identity-service",from:"biometric-worker",to:"identity-service",protocol:"512-d Vec"},{id:"identity-service->storage",from:"identity-service",to:"storage",protocol:"1:N Match"},{id:"storage->payment-adapter",from:"storage",to:"payment-adapter",protocol:"Sale / Void"},{id:"payment-adapter->audit-service",from:"payment-adapter",to:"audit-service",protocol:"SHA-256"}],Tt={"android-pos":"android-pos",android_pos:"android-pos",android:"android-pos",gateway:"gateway",nats:"nats","biometric-worker":"biometric-worker",biometric_worker:"biometric-worker","identity-service":"identity-service",identity_service:"identity-service",qdrant:"storage",postgres:"storage",postgresql:"storage",storage:"storage","payment-adapter":"payment-adapter",payment_adapter:"payment-adapter","audit-service":"audit-service",audit_service:"audit-service"};function re(r){const e=r.trim().toLowerCase();if(e.length===0||e==="tooling")return null;const t=Tt[e];return t!==void 0?t:e.includes("qdrant")||e.includes("postgres")||e.includes("sqlx")||e.includes("storage")?"storage":e.includes("android")||e.includes("bestshot")?"android-pos":e.includes("biometric")||e.includes("minifasnet")||e.includes("sface")?"biometric-worker":e.includes("identity")?"identity-service":e.includes("payment")||e.includes("bank")?"payment-adapter":e.includes("audit")?"audit-service":e.includes("gateway")?"gateway":e.includes("nats")||e.includes("jetstream")?"nats":null}function fe(r,e,t){const s=re(r);if(s!==null)return s;const i=re(e);return i!==null?i:re(t)}const O="http://www.w3.org/2000/svg",ne=440,$t=850,St=10,kt=new Map(x.map((r,e)=>[r.id,e]));function Ae(r){const e=[];for(const a of r){const n=kt.get(a);n!==void 0&&e[e.length-1]!==n&&e.push(n)}if(e.length<2)return q;const t=new Set,s=[];for(let a=0;a<e.length-1;a+=1){const n=e[a],l=e[a+1];if(!(n===void 0||l===void 0||l<=n))for(let c=n;c<l;c+=1){if(t.has(c))continue;const u=q[c];u!==void 0&&(t.add(c),s.push(u))}}if(s.length>0)return s;const i=Math.max(...e);return i>0?q.slice(0,i):q}function Lt(r){switch(r){case"error":return"url(#pipeline-arrow-error)";case"warn":return"url(#pipeline-arrow-warn)";case"active":return"url(#pipeline-arrow-active)";case"idle":return"url(#pipeline-arrow)"}}class Et{#e;#t;#s;#a=null;#i=null;#r=null;#o=null;#n=new Map;#l=null;#c=new Map;#p=!1;#d=!1;#u=null;constructor(e,t,s){this.#e=e,this.#t=t,this.#s=s,this.#h(),this.#m(),this.recompute()}get isAnimating(){return this.#p}recompute(){if(this.#d||this.#a===null||this.#i===null)return;const e=this.#e.getBoundingClientRect();if(e.width<=0||e.height<=0)return;this.#t.setAttribute("viewBox",`0 0 ${e.width} ${e.height}`),this.#t.setAttribute("width",String(e.width)),this.#t.setAttribute("height",String(e.height));const t=new Map;for(const[s,i]of this.#n)t.set(s,{pathClass:i.pathEl.getAttribute("class")??"pipeline-edge",markerEnd:i.pathEl.getAttribute("marker-end")??"url(#pipeline-arrow)",pillClass:i.pillRectEl.getAttribute("class")??"pipeline-edge-pill",textClass:i.pillTextEl.getAttribute("class")??"pipeline-edge-text"});this.#a.innerHTML="",this.#i.innerHTML="",this.#n.clear();for(const s of q){const i=this.#v(s.from),a=this.#v(s.to);if(i===null||a===null)continue;const n=this.#w(i.getBoundingClientRect(),a.getBoundingClientRect(),e),l=t.get(s.id),c=document.createElementNS(O,"path");c.setAttribute("d",n.d),c.setAttribute("class",l?.pathClass??"pipeline-edge"),c.setAttribute("marker-end",l?.markerEnd??"url(#pipeline-arrow)"),c.dataset.edgeId=s.id,this.#a.appendChild(c);const u=this.#g(s,n.labelX,n.labelY,l?.pillClass??"pipeline-edge-pill",l?.textClass??"pipeline-edge-text");this.#i.appendChild(u.groupEl);let d=0;try{d=c.getTotalLength()}catch{d=120}this.#n.set(s.id,{id:s.id,from:s.from,to:s.to,pathEl:c,pillRectEl:u.rectEl,pillTextEl:u.textEl,length:d})}}setStaticHighlight(e,t){this.#b();const s=Ae(e),i=new Set(e);for(const n of s)i.add(n.from),i.add(n.to);const a=s[s.length-1]?.to??e[e.length-1];for(const n of x){const l=this.#v(n.id);l!==null&&i.has(n.id)&&(n.id===a&&t==="error"?l.classList.add("is-error"):n.id===a&&t==="warn"?l.classList.add("is-warn"):l.classList.add("is-active"))}for(let n=0;n<s.length;n+=1){const l=s[n];if(l===void 0)continue;const c=this.#n.get(l.id);if(c===void 0)continue;const u=n===s.length-1,d=u&&t==="error"?"error":u&&t==="warn"?"warn":"active";this.#f(c,d)}}animateFlow(e,t="ok"){if(this.#d)return;this.stopAnimation(),this.recompute(),this.#b();const s=Ae(e);if(s.length===0)return;const i=performance.now(),a=s.map((u,d)=>{const p=i+d*ne,h=d===s.length-1;return{from:u.from,to:u.to,edgeId:u.id,startTime:p,endTime:p+ne,isFailure:h&&(t==="error"||t==="warn")}}),n=a[0];n!==void 0&&this.#T(n.from,"active"),this.#y(!0);const l=new Set,c=u=>{if(this.#d||!this.#p||this.#r===null)return;this.#r.innerHTML="";let d=!0;for(const p of a){const h=this.#n.get(p.edgeId);if(h===void 0)continue;if(u<p.startTime){d=!1;continue}const b=Math.min(1,(u-p.startTime)/ne),f=p.isFailure?t==="error"?"error":"warn":"active";if(this.#f(h,f),b<1)d=!1,this.#$(h.pathEl,h.length,b);else{const y=`${p.startTime}:${p.to}`;l.has(y)||(l.add(y),this.#T(p.to,f))}}if(d){this.#r.innerHTML="",this.#l=null,this.#y(!1);return}this.#l=requestAnimationFrame(c)};this.#l=requestAnimationFrame(c)}stopAnimation(){this.#l!==null&&(cancelAnimationFrame(this.#l),this.#l=null),this.#r!==null&&(this.#r.innerHTML=""),this.#y(!1)}destroy(){this.#d=!0,this.stopAnimation();for(const e of this.#c.values())clearTimeout(e);this.#c.clear(),this.#o!==null&&(this.#o.disconnect(),this.#o=null),this.#u!==null&&(window.removeEventListener("resize",this.#u),this.#u=null)}#h(){this.#t.innerHTML=`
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
        <marker
          id="pipeline-arrow-warn"
          viewBox="0 0 10 10"
          refX="8"
          refY="5"
          markerWidth="6.5"
          markerHeight="6.5"
          orient="auto-start-reverse"
        >
          <path d="M 1 1.5 L 8.5 5 L 1 8.5 z" fill="var(--amber)"></path>
        </marker>
        <marker
          id="pipeline-arrow-error"
          viewBox="0 0 10 10"
          refX="8"
          refY="5"
          markerWidth="6.5"
          markerHeight="6.5"
          orient="auto-start-reverse"
        >
          <path d="M 1 1.5 L 8.5 5 L 1 8.5 z" fill="var(--rose)"></path>
        </marker>
      </defs>
    `,this.#a=document.createElementNS(O,"g"),this.#a.setAttribute("class","pipeline-edges-layer"),this.#i=document.createElementNS(O,"g"),this.#i.setAttribute("class","pipeline-labels-layer"),this.#r=document.createElementNS(O,"g"),this.#r.setAttribute("class","pipeline-particles-layer"),this.#t.appendChild(this.#a),this.#t.appendChild(this.#i),this.#t.appendChild(this.#r)}#m(){typeof ResizeObserver<"u"&&(this.#o=new ResizeObserver(()=>{this.recompute()}),this.#o.observe(this.#e)),this.#u=()=>{this.recompute()},window.addEventListener("resize",this.#u)}#v(e){return this.#e.querySelector(`.pipeline-card[data-node-id="${e}"]`)}#w(e,t,s){const i=e.left-s.left,a=e.right-s.left,n=e.top-s.top,l=e.bottom-s.top,c=(i+a)/2,u=(n+l)/2,d=t.left-s.left,p=t.right-s.left,h=t.top-s.top,b=t.bottom-s.top,f=(d+p)/2,y=(h+b)/2,T=Math.abs(u-y)<48,_=Math.abs(c-f)<40;if(T&&d>a){const E=a+4,P=d-6,A=(u+y)/2;return{d:`M ${E.toFixed(1)} ${A.toFixed(1)} L ${P.toFixed(1)} ${A.toFixed(1)}`,labelX:(E+P)/2,labelY:A}}if(T&&i>p){const E=i-4,P=p+6,A=(u+y)/2;return{d:`M ${E.toFixed(1)} ${A.toFixed(1)} L ${P.toFixed(1)} ${A.toFixed(1)}`,labelX:(E+P)/2,labelY:A}}if(_&&h>l){const E=(c+f)/2,P=l+4,A=h-6;return{d:`M ${E.toFixed(1)} ${P.toFixed(1)} L ${E.toFixed(1)} ${A.toFixed(1)}`,labelX:E,labelY:(P+A)/2}}if(_&&n>b){const E=(c+f)/2,P=n-4,A=b+6;return{d:`M ${E.toFixed(1)} ${P.toFixed(1)} L ${E.toFixed(1)} ${A.toFixed(1)}`,labelX:E,labelY:(P+A)/2}}const $=h>=l-8,k=c,N=$?l+4:n-4,I=f,M=$?h-6:b+6,C=(N+M)/2,w=I-k,L=w>=0?1:-1,B=$?1:-1,H=Math.max(0,Math.min(St,Math.abs(w)/2,Math.abs(C-N),Math.abs(M-C)));return{d:[`M ${k.toFixed(1)} ${N.toFixed(1)}`,`L ${k.toFixed(1)} ${(C-B*H).toFixed(1)}`,`Q ${k.toFixed(1)} ${C.toFixed(1)} ${(k+L*H).toFixed(1)} ${C.toFixed(1)}`,`L ${(I-L*H).toFixed(1)} ${C.toFixed(1)}`,`Q ${I.toFixed(1)} ${C.toFixed(1)} ${I.toFixed(1)} ${(C+B*H).toFixed(1)}`,`L ${I.toFixed(1)} ${M.toFixed(1)}`].join(" "),labelX:(k+I)/2,labelY:C}}#g(e,t,s,i,a){const n=document.createElementNS(O,"g");n.setAttribute("class","pipeline-edge-label"),n.dataset.edgeId=e.id;const l=Math.max(44,Math.round(e.protocol.length*5.6+10)),c=18,u=document.createElementNS(O,"rect");u.setAttribute("class",i),u.setAttribute("x",(t-l/2).toFixed(1)),u.setAttribute("y",(s-c/2).toFixed(1)),u.setAttribute("width",String(l)),u.setAttribute("height",String(c)),u.setAttribute("rx","9");const d=document.createElementNS(O,"text");return d.setAttribute("class",a),d.setAttribute("x",t.toFixed(1)),d.setAttribute("y",s.toFixed(1)),d.textContent=e.protocol,n.appendChild(u),n.appendChild(d),{groupEl:n,rectEl:u,textEl:d}}#f(e,t){e.pathEl.classList.remove("is-active","is-warn","is-error"),e.pillRectEl.classList.remove("is-active","is-warn","is-error"),e.pillTextEl.classList.remove("is-active","is-warn","is-error"),t==="active"?(e.pathEl.classList.add("is-active"),e.pillRectEl.classList.add("is-active"),e.pillTextEl.classList.add("is-active")):t==="warn"?(e.pathEl.classList.add("is-warn"),e.pillRectEl.classList.add("is-warn"),e.pillTextEl.classList.add("is-warn")):t==="error"&&(e.pathEl.classList.add("is-error"),e.pillRectEl.classList.add("is-error"),e.pillTextEl.classList.add("is-error")),e.pathEl.setAttribute("marker-end",Lt(t))}#$(e,t,s){if(this.#r===null||t<=0)return;const i=[.1,.05,0],a=[2.6,3.8,5.2],n=[.28,.55,1];for(let l=0;l<i.length;l+=1){const c=i[l]??0,u=Math.max(0,Math.min(1,s-c)),d=e.getPointAtLength(u*t);if(l===i.length-1){const h=document.createElementNS(O,"circle");h.setAttribute("cx",d.x.toFixed(1)),h.setAttribute("cy",d.y.toFixed(1)),h.setAttribute("r","11"),h.setAttribute("class","pipeline-particle-halo"),this.#r.appendChild(h)}const p=document.createElementNS(O,"circle");p.setAttribute("cx",d.x.toFixed(1)),p.setAttribute("cy",d.y.toFixed(1)),p.setAttribute("r",String(a[l]??4)),p.setAttribute("opacity",String(n[l]??1)),p.setAttribute("class","pipeline-particle"),this.#r.appendChild(p)}}#T(e,t){const s=this.#v(e);if(s===null)return;s.classList.remove("is-pulse"),t==="error"?s.classList.add("is-error"):t==="warn"?s.classList.add("is-warn"):s.classList.add("is-active"),s.offsetWidth,s.classList.add("is-pulse");const i=this.#c.get(e);i!==void 0&&clearTimeout(i);const a=setTimeout(()=>{s.classList.remove("is-pulse"),this.#c.delete(e)},$t);this.#c.set(e,a)}#b(){for(const e of this.#n.values())this.#f(e,"idle");for(const e of x)this.#v(e.id)?.classList.remove("is-active","is-pulse","is-warn","is-error")}#y(e){this.#p!==e&&(this.#p=e,this.#s?.(e))}}const At="pipeline:",Ce="pipeline:recent-flows",xe=["happy_payment","spoof_blocked","enrollment","bank_decline"];function Ct(r){if(r===null)return x.map(t=>t.id);const e=[];for(const t of r.hops){const s=fe(t.node,t.service,t.operation);s!==null&&e[e.length-1]!==s&&e.push(s)}return e.length>=2?e:x.map(t=>t.id)}function xt(r){if(r===null)return"ok";const e=`${r.status} ${r.outcome??""}`.toLowerCase();return e.includes("error")||e.includes("fail")||e.includes("spoof")||e.includes("decline")||e.includes("blocked")?"error":e.includes("warn")||e.includes("ambiguous")?"warn":"ok"}function It(r){const e=q.find(s=>s.to===r);return e!==void 0?e.protocol:q.find(s=>s.from===r)?.protocol??"HTTPS mTLS"}class Mt extends S{#e;#t=null;#s="happy_payment";#a=null;#i=!1;#r=!1;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"change",e=>{const t=e.target instanceof HTMLSelectElement?e.target:null;if(t!==null&&t.dataset.role==="scenario-select"){const s=t.value;xe.includes(s)&&(this.#s=s)}}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null||X(s,e,this.#e.layout))return;switch(s.dataset.action){case"simulate":this.#o(this.#s);break;case"clear-sim":this.#o("clear");break;case"animate":this.#n();break;case"open-service":{const a=s.dataset.service;a!==void 0&&a.length>0&&this.#e.store.openServiceInTerminal(a);break}case"select-flow":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&(this.#a=a,this.#e.store.set("selectedTraceId",a),this.#h(),this.#l(a));break}case"open-waterfall":{e.stopPropagation();const a=s.dataset.requestId;a!==void 0&&a.length>0&&this.#e.store.openTrace(a);break}}}),this.own(this.#e.bus.on("pipeline:animate",({requestId:e})=>{e!==null&&(this.#a=e),requestAnimationFrame(()=>{this.#t?.recompute(),this.#l(this.#a)})})),this.own(this.#e.bus.on("simulation:triggered",({requestId:e})=>{this.#a=e,this.#e.store.get("activeView")==="pipeline"&&(this.#d(),requestAnimationFrame(()=>{this.#t?.recompute(),this.#l(e)}))})),this.own(this.#e.store.subscribe("activeView",e=>{e==="pipeline"&&(this.#d(),requestAnimationFrame(()=>{this.#t?.recompute()}))})),this.own(this.#e.store.subscribe("nodeMetrics",()=>{this.#e.store.get("activeView")==="pipeline"&&this.#u()})),this.own(this.#e.store.subscribe("traces",()=>{this.#e.store.get("activeView")==="pipeline"&&this.#h()})),this.own(this.#e.i18n.subscribe(()=>{this.#c()})),this.own(this.#e.layout.subscribe(()=>{this.#p()})),this.#c()}onDestroy(){this.#t?.destroy(),this.#t=null}async#o(e){if(!this.#i){this.#i=!0,this.#m();try{const t=await je(this.#e,e);this.#d(),t!==null?(this.#a=t,requestAnimationFrame(()=>{this.#t?.recompute(),this.#l(t)})):this.#t?.stopAnimation()}finally{this.#i=!1,this.#m()}}}#n(){if(this.#t!==null){if(this.#t.isAnimating){this.#t.stopAnimation();return}this.#l(this.#a)}}#l(e){if(this.#t===null)return;const t=this.#e.store.get("traces"),s=(e!==null?t.find(n=>n.request_id===e):void 0)??t[0]??null,i=Ct(s),a=xt(s);this.#t.animateFlow(i,a)}#c(){this.#t?.destroy(),this.#t=null;const{i18n:e,store:t}=this.#e,s=t.get("nodeMetrics"),i=xe.map(c=>{const u=c===this.#s?" selected":"";return`<option value="${v(c)}"${u}>${o(e.t(He(c)))}</option>`}).join(""),a=x.map(c=>{const u=s[c.id],d=ve(u.status),p=It(c.id);return`
        <article
          class="pipeline-card pipeline-card--r${c.row}-c${c.col} tile tile--interactive"
          data-node-id="${v(c.id)}"
          data-action="open-service"
          data-service="${v(c.filterService)}"
          role="button"
          tabindex="0"
        >
          <div class="pipeline-card__top">
            <span class="pipeline-card__step">${o(c.step)}</span>
            <span class="pipeline-card__icon">${g(Be(c.icon),"icon--md")}</span>
            <span class="${d}" data-metric-dot="${v(c.id)}" aria-hidden="true"></span>
          </div>

          <div class="pipeline-card__body">
            <h3 class="pipeline-card__title">${o(e.t(c.titleKey))}</h3>
            <p class="pipeline-card__role">${o(e.t(c.subtitleKey))}</p>
            <span class="pipeline-card__proto">${o(p)}</span>
          </div>

          <div class="pipeline-card__metrics">
            <div class="pipeline-card__metric-group">
              <span class="pipeline-card__events" data-metric-count="${v(c.id)}">${u.count} ${o(e.t("pipeline.requests"))}</span>
            </div>
            <span class="pipeline-card__latency" data-metric-latency="${v(c.id)}">${o(ge(u.lastLatencyMs))}</span>
          </div>
        </article>
      `}).join("");this.root.innerHTML=`
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${o(e.t("pipeline.title"))}</h1>
          <p class="view-header__subtitle">${o(e.t("pipeline.subtitle"))}</p>
        </div>
      </header>

      <div data-role="pipeline-restore"></div>

      <div class="pipeline-toolbar">
        <div class="pipeline-toolbar__group">
          <label class="pipeline-toolbar__label" for="pipeline-scenario-select">${o(e.t("nav.sectionActions"))}</label>
          <select id="pipeline-scenario-select" class="pipeline-toolbar__select" data-role="scenario-select">
            ${i}
          </select>
          <button type="button" class="btn btn--gold" data-action="simulate" data-role="btn-simulate">
            ${g("i-zap","icon--sm")}
            <span>${o(e.t("nav.quickSimulate"))}</span>
          </button>
        </div>

        <div class="pipeline-toolbar__group">
          <button type="button" class="btn btn--primary" data-action="animate" data-role="btn-animate">
            ${g("i-play","icon--sm")}
            <span data-role="animate-label">${o(e.t("pipeline.animateFlow"))}</span>
          </button>
          <button type="button" class="btn btn--ghost" data-action="clear-sim" data-role="btn-clear">
            ${g("i-trash","icon--sm")}
            <span>${o(e.t("scenario.clear"))}</span>
          </button>
        </div>
      </div>

      <section class="pipeline-stage">
        <div class="pipeline-stage__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${o(e.t("pipeline.title"))}</span>
            <h2 class="panel__title">${o(e.t("pipeline.liveFlow"))}</h2>
          </div>
          <div class="flex-row flex-wrap gap-3">
            <span class="badge badge--neutral"><span class="live-dot live-dot--idle"></span>${o(e.t("pipeline.legendIdle"))}</span>
            <span class="badge badge--ok"><span class="live-dot"></span>${o(e.t("pipeline.legendOk"))}</span>
            <span class="badge badge--warn"><span class="live-dot live-dot--warn"></span>${o(e.t("pipeline.legendWarn"))}</span>
            <span class="badge badge--error"><span class="live-dot live-dot--error"></span>${o(e.t("pipeline.legendError"))}</span>
          </div>
        </div>

        <div class="pipeline-stage__canvas" data-role="pipeline-canvas">
          <svg class="pipeline-svg-overlay" data-role="pipeline-svg" aria-hidden="true"></svg>
          <div class="pipeline-rows">${a}</div>
        </div>
      </section>

      <section class="panel" data-role="recent-flows-panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${o(e.t("traces.listTitle"))}</span>
            <h2 class="panel__title">${o(e.t("overview.recentTracesTitle"))}</h2>
          </div>
          <div class="panel__actions">
            ${D(Ce,e)}
          </div>
        </div>
        <div class="panel__body" data-role="recent-flows"></div>
      </section>
    `;const n=m("[data-role='pipeline-canvas']",this.root),l=this.root.querySelector("[data-role='pipeline-svg']");n!==null&&l!==null&&(this.#t=new Et(n,l,c=>{this.#r=c,this.#m()})),this.#p(),this.#h(),this.#m()}#p(){const e=m("[data-role='pipeline-restore']",this.root);e!==null&&(e.innerHTML=G(At,this.#e.layout,this.#e.i18n));const t=m("[data-role='recent-flows-panel']",this.root);if(t!==null){const s=this.#e.layout.isDismissed(Ce);t.classList.toggle("is-hidden",s)}}#d(){this.#u(),this.#h()}#u(){const e=this.#e.store.get("nodeMetrics"),t=this.#e.i18n.t("pipeline.requests");for(const s of x){const i=e[s.id],a=m(`[data-metric-count="${s.id}"]`,this.root),n=m(`[data-metric-latency="${s.id}"]`,this.root),l=m(`[data-metric-dot="${s.id}"]`,this.root);a!==null&&(a.textContent=`${i.count} ${t}`),n!==null&&(n.textContent=ge(i.lastLatencyMs)),l!==null&&(l.className=ve(i.status))}}#h(){const e=m("[data-role='recent-flows']",this.root);if(e===null)return;const t=this.#e.store.get("traces"),{i18n:s}=this.#e;if(t.length===0){e.innerHTML=`
        <div class="empty-state">
          <span class="empty-state__icon">${g("i-git-branch","icon--md")}</span>
          <p class="empty-state__text">${o(s.t("pipeline.noHops"))}</p>
        </div>
      `;return}const i=this.#a??this.#e.store.get("selectedTraceId");e.innerHTML=`
      <div class="recent-flows-grid">
        ${t.slice(0,12).map(a=>{const n=a.request_id===i,l=te(a.status,a.outcome),c=a.outcome??a.status;return`
              <article
                class="flow-card tile tile--interactive${n?" is-selected":""}"
                data-action="select-flow"
                data-request-id="${v(a.request_id)}"
                role="button"
                tabindex="0"
              >
                <div class="flow-card__head">
                  <span class="flow-card__id">${o(a.request_id)}</span>
                  <span class="${l}">${o(c)}</span>
                </div>
                <div class="flow-card__summary">
                  ${o(a.flow_kind)} · ${o(s.t("traces.hopsCount",{count:a.hops.length}))} · ${Math.round(a.total_duration_ms)} ms
                </div>
                <div class="flow-card__meta">
                  <span>${o(a.current_node)}</span>
                  <button
                    type="button"
                    class="btn btn--sm btn--ghost"
                    data-action="open-waterfall"
                    data-request-id="${v(a.request_id)}"
                  >
                    <span>${o(s.t("overview.inspectTrace"))}</span>
                    ${g("i-arrow-right","icon--sm")}
                  </button>
                </div>
              </article>
            `}).join("")}
      </div>
    `}#m(){const e=m("[data-role='btn-simulate']",this.root),t=m("[data-role='btn-clear']",this.root),s=m("[data-role='animate-label']",this.root);e!==null&&(e.disabled=this.#i),t!==null&&(t.disabled=this.#i),s!==null&&(s.textContent=this.#e.i18n.t(this.#r?"pipeline.stopAnimation":"pipeline.animateFlow"))}}const oe="services:";class Pt extends S{#e;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"click",t=>{const i=(t.target instanceof Element?t.target:null)?.closest("[data-action]");if(i==null||X(i,t,this.#e.layout))return;const a=i.dataset.action;if(a==="open-service"){const n=i.dataset.service;n!==void 0&&n.length>0&&this.#e.store.openServiceInTerminal(n)}else a==="open-pipeline"&&this.#e.store.setActiveView("pipeline")}),this.on(this.root,"keydown",t=>{if(t.key!=="Enter"&&t.key!==" ")return;const s=t.target instanceof HTMLElement?t.target:null;if(!(s===null||s.tagName==="BUTTON")&&s.dataset.action==="open-service"){t.preventDefault();const i=s.dataset.service;i!==void 0&&i.length>0&&this.#e.store.openServiceInTerminal(i)}});const e=()=>{this.#e.store.get("activeView")==="services"&&this.#t()};this.own(this.#e.store.subscribe("activeView",e)),this.own(this.#e.store.subscribe("nodeMetrics",e)),this.own(this.#e.store.subscribe("services",e)),this.own(this.#e.layout.subscribe(e)),this.own(this.#e.i18n.subscribe(()=>this.#t())),this.#t()}#t(){const{store:e,i18n:t,layout:s}=this.#e,i=e.get("nodeMetrics"),a=x.filter(l=>!s.isDismissed(`${oe}${l.id}`)),n=a.length===0?`
          <div class="panel">
            <div class="panel__body">
              <div class="empty-state">
                <span class="empty-state__icon">${g("i-layers","icon--md")}</span>
                <p class="empty-state__text">${o(t.t("overview.servicesEmpty"))}</p>
              </div>
            </div>
          </div>
        `:`
          <div class="grid-services">
            ${a.map(l=>{const c=`${oe}${l.id}`,u=s.isWideTile(c)?" tile-wide":"",d=i[l.id],p=ve(d.status),h=[];if(d.errorCount>0&&h.push(`<span class="badge badge--error">${d.errorCount} ${o(t.t("pipeline.errors"))}</span>`),d.warnCount>0&&h.push(`<span class="badge badge--warn">${d.warnCount} ${o(t.t("pipeline.warnings"))}</span>`),h.length===0){const b=d.status==="ok"?"pipeline.legendOk":"pipeline.legendIdle",f=d.status==="ok"?"badge--ok":"badge--neutral";h.push(`<span class="badge ${f}">${o(t.t(b))}</span>`)}return`
                  <article
                    class="service-card tile tile--interactive${u}"
                    data-tile-id="${v(c)}"
                    data-action="open-service"
                    data-service="${v(l.filterService)}"
                    role="button"
                    tabindex="0"
                  >
                    <div class="service-card__head">
                      <div class="service-card__ident">
                        <span class="service-card__icon">${g(Be(l.icon),"icon--md")}</span>
                        <div class="service-card__titles">
                          <span class="service-card__name">${o(t.t(l.titleKey))}</span>
                          <span class="service-card__role">${o(t.t(l.subtitleKey))}</span>
                        </div>
                      </div>
                      <div class="flex-row gap-2">
                        <span class="${p}" aria-hidden="true"></span>
                        ${Je(c,s,t,{resizable:!0})}
                      </div>
                    </div>

                    <div class="service-card__metrics">
                      <div class="service-card__stat">
                        <span class="service-card__stat-label">${o(t.t("pipeline.requests"))}</span>
                        <span class="service-card__stat-val">${d.count}</span>
                      </div>
                      <div class="service-card__stat">
                        <span class="service-card__stat-label">${o(t.t("pipeline.latency"))}</span>
                        <span class="service-card__stat-val">${o(ge(d.lastLatencyMs))}</span>
                      </div>
                    </div>

                    <div class="service-card__foot">
                      <div class="service-card__chips">${h.join("")}</div>
                      <span class="text-mono text-muted">${o(t.t("pipeline.stepLabel",{step:l.step}))}</span>
                    </div>
                  </article>
                `}).join("")}
          </div>
        `;this.root.innerHTML=`
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${o(t.t("services.title"))}</h1>
          <p class="view-header__subtitle">${o(t.t("services.subtitle"))}</p>
        </div>
        <div class="view-header__actions">
          <button type="button" class="btn btn--sm" data-action="open-pipeline">
            ${g("i-git-branch","icon--sm")}
            <span>${o(t.t("overview.viewPipeline"))}</span>
          </button>
        </div>
      </header>

      ${G(oe,s,t)}
      ${n}
    `}}const le="settings:",ce="settings:capture",de="settings:log-level",ue="settings:parsers",Ft=[{level:"off",titleKey:"level.off",descKey:"level.offDesc"},{level:"important",titleKey:"level.important",descKey:"level.importantDesc"},{level:"all",titleKey:"level.all",descKey:"level.allDesc"}],Dt=[{scope:"both",labelKey:"settings.scopeBoth"},{scope:"local",labelKey:"settings.scopeLocal"},{scope:"docker",labelKey:"settings.scopeDocker"}];function Nt(r){return r==="off"||r==="important"||r==="all"}function Ot(r){return r==="both"||r==="local"||r==="docker"}class Rt extends S{#e;#t="both";#s=!1;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"click",t=>{const i=(t.target instanceof Element?t.target:null)?.closest("[data-action]");if(i==null||X(i,t,this.#e.layout))return;switch(i.dataset.action){case"toggle-runtime":this.#a();break;case"set-scope":{const n=i.dataset.scope;n!==void 0&&Ot(n)&&(this.#t=n,this.#r());break}case"set-level":{const n=i.dataset.level;n!==void 0&&Nt(n)&&this.#i(n);break}case"refresh-all":this.#e.stream.refreshAll();break}});const e=()=>{this.#e.store.get("activeView")==="settings"&&this.#r()};this.own(this.#e.store.subscribe("activeView",e)),this.own(this.#e.store.subscribe("runtimeEnabled",e)),this.own(this.#e.store.subscribe("logLevel",e)),this.own(this.#e.store.subscribe("parsers",e)),this.own(this.#e.layout.subscribe(e)),this.own(this.#e.i18n.subscribe(()=>this.#r())),this.#r()}async#a(){if(!this.#s){this.#s=!0,this.#r();try{await We(this.#e)}finally{this.#s=!1,this.#r()}}}async#i(e){if(!this.#s){this.#s=!0,this.#r();try{const t=await this.#e.api.setLogLevel(e,this.#t,this.#e.signal);this.#e.store.setLogLevel(t),this.#e.toast.show(this.#e.i18n.t("toast.logLevelUpdated",{local:t.local,docker:t.docker}),"ok")}catch(t){this.#e.toast.show(this.#e.i18n.t("toast.logLevelError",{message:we(t)}),"error")}finally{this.#s=!1,this.#r()}}}#r(){const{store:e,i18n:t,layout:s}=this.#e,i=e.get("runtimeEnabled"),a=e.get("logLevel"),n=e.get("parsers"),l=this.#t==="docker"?a.docker.toLowerCase():a.local.toLowerCase(),c=Dt.map(({scope:_,labelKey:$})=>{const k=this.#t===_;return`
        <button
          type="button"
          class="segmented__btn${k?" is-active":""}"
          data-action="set-scope"
          data-scope="${v(_)}"
          aria-pressed="${k?"true":"false"}"
        >${o(t.t($))}</button>
      `}).join(""),u=Ft.map(_=>{const $=l===_.level;return`
        <button
          type="button"
          class="level-card tile tile--interactive${$?" is-active":""}"
          data-action="set-level"
          data-level="${v(_.level)}"
          ${this.#s?"disabled":""}
        >
          <div class="level-card__head">
            <span class="level-card__name">${o(t.t(_.titleKey))}</span>
            ${$?`<span class="badge badge--ok">${o(t.t("pipeline.legendOk"))}</span>`:`<span class="badge badge--neutral">${o(_.level)}</span>`}
          </div>
          <p class="level-card__desc">${o(t.t(_.descKey))}</p>
        </button>
      `}).join(""),d=n.filter(_=>!s.isDismissed(`${le}parser:${_.format_id}`)),p=d.length===0?'<p class="text-muted">—</p>':`
          <div class="parser-list">
            ${d.map(_=>{const $=`${le}parser:${_.format_id}`;return`
                  <article class="parser-card tile" data-tile-id="${v($)}">
                    <div class="parser-card__head">
                      <span class="parser-card__name">${o(_.format_id)}</span>
                      <div class="flex-row gap-2">
                        <span class="badge badge--info">LogLineParser</span>
                        ${D($,t)}
                      </div>
                    </div>
                    <p class="parser-card__desc">${o(_.description)}</p>
                  </article>
                `}).join("")}
          </div>
        `,h=s.isDismissed(ce)?"":`
        <section class="panel" data-tile-id="${v(ce)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${o(t.t("nav.settings"))}</span>
              <h2 class="panel__title">${o(t.t("settings.captureTitle"))}</h2>
            </div>
            <div class="panel__actions">
              <span class="badge ${i?"badge--live":"badge--warn"}">
                ${o(t.t(i?"settings.captureEnabled":"settings.captureDisabled"))}
              </span>
              ${D(ce,t)}
            </div>
          </div>
          <div class="panel__body">
            <div class="runtime-control">
              <div class="runtime-control__copy">
                <span class="runtime-control__title">${o(t.t(i?"settings.captureEnabled":"settings.captureDisabled"))}</span>
                <p class="runtime-control__desc">${o(t.t("settings.captureDesc"))}</p>
              </div>
              <button
                type="button"
                class="btn ${i?"btn--danger":"btn--primary"}"
                data-action="toggle-runtime"
                ${this.#s?"disabled":""}
              >
                ${g("i-power","icon--sm")}
                <span>${o(t.t(i?"terminal.pause":"terminal.resume"))}</span>
              </button>
            </div>
          </div>
        </section>
      `,b=s.isDismissed(de)?"":`
        <section class="panel" data-tile-id="${v(de)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${o(t.t("overview.kpiLogLevel"))}</span>
              <h2 class="panel__title">${o(t.t("settings.logLevelTitle"))}</h2>
              <p class="panel__subtitle">${o(t.t("settings.logLevelDesc"))}</p>
            </div>
            <div class="panel__actions">
              <div class="segmented" role="group">${c}</div>
              ${D(de,t)}
            </div>
          </div>
          <div class="panel__body">
            <div class="level-cards">${u}</div>
          </div>
          <div class="panel__foot">
            <span class="text-mono">${o(t.t("settings.localLevel"))}: <strong>${o(a.local)}</strong> (${o(t.t("settings.sourceLabel",{source:a.local_source}))})</span>
            <span class="text-mono">${o(t.t("settings.dockerLevel"))}: <strong>${o(a.docker)}</strong> (${o(t.t("settings.sourceLabel",{source:a.docker_source}))})</span>
          </div>
        </section>
      `,f=s.isDismissed(ue)?"":`
        <section class="panel" data-tile-id="${v(ue)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${o(t.t("drawer.fieldFormat"))}</span>
              <h2 class="panel__title">${o(t.t("settings.parsersTitle"))}</h2>
              <p class="panel__subtitle">${o(t.t("settings.parsersDesc"))}</p>
            </div>
            <div class="panel__actions">
              <span class="badge badge--info">${d.length}</span>
              ${D(ue,t)}
            </div>
          </div>
          <div class="panel__body">${p}</div>
        </section>
      `,y=h.length>0||b.length>0?`<div class="settings-stack">${h}${b}</div>`:"",T=y.length>0&&f.length>0?`<div class="settings-grid">${y}${f}</div>`:`${y}${f}`;this.root.innerHTML=`
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${o(t.t("settings.title"))}</h1>
          <p class="view-header__subtitle">${o(t.t("settings.subtitle"))}</p>
        </div>
        <div class="view-header__actions">
          <button type="button" class="btn btn--sm" data-action="refresh-all">
            ${g("i-refresh","icon--sm")}
            <span>${o(t.t("topbar.refresh"))}</span>
          </button>
        </div>
      </header>

      ${G(le,s,t)}
      ${T}
    `}}function qt(r){const e=JSON.stringify(r,null,2);return o(e).replace(/(&quot;(\\u[a-zA-Z0-9]{4}|\\[^u]|[^\\&])*&quot;(\s*:)?|\b(true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?)/g,s=>s.startsWith("&quot;")?s.endsWith(":")?`<span class="json-key">${s}</span>`:`<span class="json-str">${s}</span>`:s==="true"||s==="false"?`<span class="json-bool">${s}</span>`:s==="null"?`<span class="json-null">${s}</span>`:`<span class="json-num">${s}</span>`)}class Bt extends S{#e;#t;#s=null;#a=null;#i=null;#r=null;constructor(e,t,s){super(e),this.#t=t,this.#e=s}onMount(){this.#s=m("#inspector-title",this.root),this.#a=m(".eyebrow",this.root),this.#i=m("#inspector-close",this.root),this.#r=m("#inspector-body",this.root),this.#i!==null&&this.on(this.#i,"click",()=>{this.#e.store.closeInspector()}),this.#t!==null&&this.on(this.#t,"click",()=>{this.#e.store.closeInspector()}),this.on(document,"keydown",e=>{e.key==="Escape"&&this.#e.store.get("drawerOpen")&&this.#e.store.closeInspector()}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null)return;const i=this.#e.store.getSelectedLog();if(i===null)return;switch(s.dataset.action){case"copy-json":this.#o(i);break;case"filter-trace":i.request_id!==null&&(this.#e.store.openTraceInTerminal(i.request_id),this.#e.store.closeInspector());break;case"open-waterfall":i.request_id!==null&&(this.#e.store.openTrace(i.request_id),this.#e.store.closeInspector());break;case"filter-service":this.#e.store.openServiceInTerminal(i.service),this.#e.store.closeInspector();break;case"filter-file":this.#e.store.openFileInTerminal(i.file_path),this.#e.store.closeInspector();break;case"toggle-bookmark":this.#e.store.toggleBookmark(i.id);break}}),this.own(this.#e.store.subscribe("drawerOpen",()=>this.#n())),this.own(this.#e.store.subscribe("selectedLogId",()=>this.#n())),this.own(this.#e.store.subscribe("bookmarks",()=>this.#n())),this.own(this.#e.i18n.subscribe(()=>this.#n())),this.#n()}async#o(e){const t=JSON.stringify(e,null,2);try{await navigator.clipboard.writeText(t),this.#e.toast.show(this.#e.i18n.t("toast.copiedJson"),"ok")}catch{this.#e.toast.show(this.#e.i18n.t("toast.copyFailed"),"error")}}#n(){const{store:e,i18n:t}=this.#e,s=e.get("drawerOpen"),i=e.getSelectedLog(),a=s&&i!==null;if(this.root.classList.toggle("is-open",a),this.root.setAttribute("aria-hidden",a?"false":"true"),this.#t!==null&&(this.#t.classList.toggle("is-open",a),this.#t.setAttribute("aria-hidden",a?"false":"true")),this.#a!==null&&(this.#a.textContent=t.t("drawer.title")),this.#i!==null){const h=t.t("drawer.close");this.#i.setAttribute("aria-label",h),this.#i.setAttribute("title",h)}if(!a||i===null){this.#s!==null&&(this.#s.textContent=t.t("drawer.title"));return}if(this.#s!==null&&(this.#s.textContent=`#${i.id} · ${i.service}`),this.#r===null)return;const n=F.severityCssModifier(i.level),l=e.get("bookmarks").has(i.id),c=Object.entries(i.fields),u=[[t.t("drawer.fieldTimestamp"),i.timestamp],[t.t("drawer.fieldLevel"),i.level.toUpperCase()],[t.t("drawer.fieldCategory"),i.category],[t.t("drawer.fieldService"),i.service],[t.t("drawer.fieldNode"),i.node||"—"],[t.t("drawer.fieldTarget"),i.target||"—"],[t.t("drawer.fieldRequestId"),i.request_id??"—"],[t.t("drawer.fieldSpan"),i.span??"—"],[t.t("drawer.fieldDuration"),i.duration_ms!==null?`${Math.round(i.duration_ms)} ms`:"—"],[t.t("drawer.fieldDecision"),i.decision??"—"],[t.t("drawer.fieldOutcome"),i.outcome??"—"],[t.t("drawer.fieldFile"),`${i.file_path}:${i.line_number}`],[t.t("drawer.fieldFormat"),i.format_id]],d=c.length===0?`<p class="text-muted">${o(t.t("drawer.noFields"))}</p>`:`
          <div class="drawer__meta-grid">
            ${c.map(([h,b])=>`
                  <div class="drawer__meta-cell">
                    <span class="drawer__meta-key">${o(h)}</span>
                    <span class="drawer__meta-val">${o(b)}</span>
                  </div>
                `).join("")}
          </div>
        `,p=i.request_id!==null?`
          <button type="button" class="btn btn--sm btn--primary" data-action="open-waterfall">
            ${g("i-activity","icon--sm")}
            <span>${o(t.t("overview.inspectTrace"))}</span>
          </button>
          <button type="button" class="btn btn--sm" data-action="filter-trace">
            ${g("i-terminal","icon--sm")}
            <span>${o(t.t("drawer.filterByTrace"))}</span>
          </button>
        `:"";this.#r.innerHTML=`
      <div class="drawer__meta-cell">
        <div class="flex-row flex-wrap gap-2">
          <span class="log-row__level log-row__level--${n}">${o(i.level.toUpperCase())}</span>
          <span class="badge badge--neutral">${o(i.service)}</span>
          ${i.simulated?`<span class="badge badge--gold">${o(t.t("terminal.simulatedBadge"))}</span>`:""}
        </div>
        <div class="log-row__msg">${o(i.message)}</div>
      </div>

      <div class="drawer__actions">
        <button type="button" class="btn btn--sm" data-action="copy-json">
          ${g("i-copy","icon--sm")}
          <span>${o(t.t("drawer.copyJson"))}</span>
        </button>
        ${p}
        <button type="button" class="btn btn--sm" data-action="filter-service">
          <span>${o(t.t("drawer.filterByService"))}</span>
        </button>
        <button type="button" class="btn btn--sm" data-action="filter-file">
          <span>${o(t.t("drawer.filterByFile"))}</span>
        </button>
        <button
          type="button"
          class="btn btn--sm${l?" is-active":""}"
          data-action="toggle-bookmark"
          aria-pressed="${l?"true":"false"}"
        >
          ${g("i-star","icon--sm")}
          <span>${o(t.t(l?"drawer.bookmarked":"drawer.bookmark"))}</span>
        </button>
      </div>

      <section>
        <h3 class="panel__eyebrow">${o(t.t("drawer.metadata"))}</h3>
        <div class="drawer__meta-grid">
          ${u.map(([h,b])=>`
                <div class="drawer__meta-cell">
                  <span class="drawer__meta-key">${o(h)}</span>
                  <span class="drawer__meta-val" title="${v(b)}">${o(b)}</span>
                </div>
              `).join("")}
        </div>
      </section>

      <section>
        <h3 class="panel__eyebrow">${o(t.t("drawer.fields"))}</h3>
        ${d}
      </section>

      <section>
        <h3 class="panel__eyebrow">${o(t.t("drawer.rawJson"))}</h3>
        <pre class="json-pre">${qt(i)}</pre>
      </section>
    `}}const Ie=500;function Ht(r){switch(r){case"all":return"category.all";case"services":return"category.services";case"docker":return"category.docker";case"android":return"category.android";case"xtask":return"category.xtask";case"stand":return"category.stand";case"tests":return"category.tests";case"reports":return"category.reports"}}function Vt(r){return r==="jsonl"||r==="json"||r==="csv"||r==="log"}function jt(r){return r==="all"||J.includes(r)}function Wt(r){return r==="ALL"||it.includes(r)}class Me extends S{#e;#t;#s;#a=null;#i="";#r=null;#o=null;#n=null;#l=null;#c=null;#p=null;#d=null;#u=null;#h=null;#m=null;#v=null;#w=null;#g=null;constructor(e,t,s,i){super(e),this.#e=t,this.#t=s,this.#s=i}setBinding(e,t){const s=this.#t!==e;this.#t=e,this.#s=t,this.root.classList.toggle("is-focused",t),s&&(this.#a=null,this.#b(!0))}onMount(){this.root.className=`terminal-pane${this.#s?" is-focused":""}`,this.on(this.root,"input",e=>{const t=e.target;t instanceof HTMLInputElement&&t.dataset.role==="search-input"&&(this.#e.store.updateTab(this.#t,{search:t.value}),this.#_())}),this.on(this.root,"change",e=>{const t=e.target;if(!(t instanceof HTMLSelectElement))return;const s=t.dataset.role;if(s==="category-select"&&jt(t.value))this.#e.store.updateTab(this.#t,{category:t.value});else if(s==="service-select")this.#e.store.updateTab(this.#t,{service:t.value});else if(s==="level-select"&&Wt(t.value))this.#e.store.updateTab(this.#t,{level:t.value});else if(s==="export-select"){const i=t.value;t.value="",Vt(i)&&this.#S(i)}}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null)return;const i=s.dataset.action,a=this.#f();if(a!==null)switch(i){case"toggle-pause":{const n=!a.paused;n?this.#a=this.#e.store.get("entries"):this.#a=null,this.#e.store.updateTab(this.#t,{paused:n});break}case"toggle-autoscroll":this.#e.store.updateTab(this.#t,{autoScroll:!a.autoScroll});break;case"toggle-bookmarks":this.#e.store.updateTab(this.#t,{bookmarksOnly:!a.bookmarksOnly});break;case"clear-req":this.#e.store.updateTab(this.#t,{requestId:""});break;case"clear-file":this.#e.store.updateTab(this.#t,{file:""});break;case"reset-filters":this.#e.store.updateTab(this.#t,{category:"all",service:"",level:"ALL",search:"",requestId:"",file:"",bookmarksOnly:!1});break;case"toggle-bookmark":{e.stopPropagation();const n=s.dataset.logId,l=n!==void 0?Number(n):Number.NaN;Number.isFinite(l)&&this.#e.store.toggleBookmark(l);break}case"open-trace":{e.stopPropagation();const n=s.dataset.requestId;n!==void 0&&n.length>0&&this.#e.store.openTrace(n);break}case"inspect-log":{const n=s.dataset.logId,l=n!==void 0?Number(n):Number.NaN;Number.isFinite(l)&&this.#e.store.openLogInspector(l);break}}}),this.own(this.#e.store.subscribe("entries",()=>{this.#e.store.get("activeView")==="terminal"&&this.#_()})),this.own(this.#e.store.subscribe("tabs",()=>{this.#e.store.get("activeView")==="terminal"&&this.#b(!1)})),this.own(this.#e.store.subscribe("bookmarks",()=>{this.#e.store.get("activeView")==="terminal"&&this.#_()})),this.own(this.#e.store.subscribe("selectedLogId",()=>{this.#e.store.get("activeView")==="terminal"&&this.#_()})),this.own(this.#e.store.subscribe("services",()=>{this.#T()})),this.own(this.#e.store.subscribe("activeView",e=>{e==="terminal"&&this.#b(!1)})),this.own(this.#e.i18n.subscribe(()=>{this.#$(),this.#b(!0)})),this.#$(),this.#b(!0)}#f(){return this.#e.store.getTab(this.#t)}#$(){const{i18n:e}=this.#e,t=[`<option value="all">${o(e.t("terminal.allCategories"))}</option>`,...J.map(i=>`<option value="${v(i)}">${o(e.t(Ht(i)))}</option>`)].join(""),s=[`<option value="ALL">${o(e.t("terminal.allLevels"))}</option>`,'<option value="ERROR">ERROR</option>','<option value="WARN">WARN+</option>','<option value="INFO">INFO+</option>','<option value="DEBUG">DEBUG+</option>','<option value="TRACE">TRACE+</option>'].join("");this.root.innerHTML=`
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
            <span>${o(e.t("terminal.autoScroll"))}</span>
          </button>
          <button type="button" class="btn btn--sm" data-action="toggle-bookmarks" data-role="btn-bookmarks">
            ${g("i-star","icon--sm")}
            <span>${o(e.t("terminal.bookmarksOnly"))}</span>
          </button>
          <select class="filter-select" data-role="export-select" aria-label="${v(e.t("terminal.export"))}">
            <option value="">${o(e.t("terminal.export"))}…</option>
            <option value="jsonl">${o(e.t("terminal.exportJsonl"))}</option>
            <option value="json">${o(e.t("terminal.exportJson"))}</option>
            <option value="csv">${o(e.t("terminal.exportCsv"))}</option>
            <option value="log">${o(e.t("terminal.exportLog"))}</option>
          </select>
        </div>
      </div>

      <div class="terminal-filters">
        <select class="filter-select" data-role="category-select" aria-label="${v(e.t("terminal.allCategories"))}">
          ${t}
        </select>

        <select class="filter-select" data-role="service-select" aria-label="${v(e.t("terminal.allServices"))}"></select>

        <select class="filter-select" data-role="level-select" aria-label="${v(e.t("terminal.allLevels"))}">
          ${s}
        </select>

        <div class="filter-search-wrap">
          <span class="filter-search-wrap__icon">${g("i-search","icon--sm")}</span>
          <input
            type="search"
            class="filter-search"
            data-role="search-input"
            placeholder="${v(e.t("terminal.searchPlaceholder"))}"
            autocomplete="off"
            spellcheck="false"
          />
        </div>

        <div class="flex-row flex-wrap gap-2" data-role="active-chips"></div>
      </div>

      <div class="log-stream" data-role="log-stream" role="list"></div>
    `,this.#r=m("[data-role='pane-title']",this.root),this.#o=m("[data-role='pane-count']",this.root),this.#n=m("[data-role='pane-buffered']",this.root),this.#l=m("[data-role='category-select']",this.root),this.#c=m("[data-role='service-select']",this.root),this.#p=m("[data-role='level-select']",this.root),this.#d=m("[data-role='search-input']",this.root),this.#u=m("[data-role='active-chips']",this.root),this.#h=m("[data-role='btn-pause']",this.root),this.#m=m("[data-role='btn-autoscroll']",this.root),this.#v=m("[data-role='btn-bookmarks']",this.root),this.#w=m("[data-role='export-select']",this.root),this.#g=m("[data-role='log-stream']",this.root),this.#i="",this.#T()}#T(){if(this.#c===null)return;const e=new Set;for(const n of x)e.add(n.filterService);for(const n of this.#e.store.get("services"))n.service.trim().length>0&&e.add(n.service.trim());const t=this.#f();t!==null&&t.service.trim().length>0&&e.add(t.service.trim());const s=Array.from(e).sort((n,l)=>n.localeCompare(l)),i=`${this.#e.i18n.locale}:${s.join("|")}`;if(i===this.#i)return;this.#i=i;const a=t?.service??"";this.#c.innerHTML=[`<option value="">${o(this.#e.i18n.t("terminal.allServices"))}</option>`,...s.map(n=>`<option value="${v(n)}">${o(n)}</option>`)].join(""),this.#c.value=a}#b(e){const t=this.#f();t!==null&&(t.paused||(this.#a=null),this.#T(),this.#y(t,e),this.#_())}#y(e,t){const{i18n:s}=this.#e;if(this.#r!==null&&(this.#r.textContent=e.title),this.#n!==null&&(e.paused&&e.bufferedCount>0?(this.#n.textContent=s.t("terminal.bufferedNotice",{count:e.bufferedCount}),this.#n.classList.remove("is-hidden")):this.#n.classList.add("is-hidden")),this.#l!==null&&this.#l.value!==e.category&&(this.#l.value=e.category),this.#c!==null&&this.#c.value!==e.service&&(this.#c.value=e.service),this.#p!==null&&this.#p.value!==e.level&&(this.#p.value=e.level),this.#d!==null&&(t||document.activeElement!==this.#d)&&(this.#d.value=e.search),this.#h!==null&&(this.#h.classList.toggle("is-active",e.paused),this.#h.innerHTML=`${g(e.paused?"i-play":"i-pause","icon--sm")}<span>${o(s.t(e.paused?"terminal.resume":"terminal.pause"))}</span>`),this.#m!==null&&this.#m.classList.toggle("is-active",e.autoScroll),this.#v!==null&&this.#v.classList.toggle("is-active",e.bookmarksOnly),this.#w!==null&&this.#w.value!==""&&(this.#w.value=""),this.#u!==null){const i=[];e.requestId.trim().length>0&&i.push(`
          <button type="button" class="btn btn--sm is-active" data-action="clear-req">
            <span>req: ${o(e.requestId)}</span>
            ${g("i-x","icon--sm")}
          </button>
        `),e.file.trim().length>0&&i.push(`
          <button type="button" class="btn btn--sm is-active" data-action="clear-file">
            <span>${o(s.t("terminal.fileFilterActive",{file:e.file}))}</span>
            ${g("i-x","icon--sm")}
          </button>
        `),(e.category!=="all"||e.service.length>0||e.level!=="ALL"||e.search.length>0||e.requestId.length>0||e.file.length>0||e.bookmarksOnly)&&i.push(`
          <button type="button" class="btn btn--sm btn--ghost" data-action="reset-filters">
            <span>${o(s.t("terminal.clearFilters"))}</span>
          </button>
        `),this.#u.innerHTML=i.join("")}}#_(){const e=this.#f();if(e===null||this.#g===null)return;const{store:t,i18n:s}=this.#e,i=e.paused&&this.#a!==null?this.#a:t.get("entries"),a=t.get("bookmarks"),n=t.get("selectedLogId"),l=F.filter(i,e,a),c=l.length>Ie?l.slice(l.length-Ie):l;if(this.#o!==null&&(this.#o.textContent=s.t("terminal.showingCount",{shown:c.length,total:i.length})),c.length===0){this.#g.innerHTML=`
        <div class="empty-state">
          <span class="empty-state__icon">${g("i-terminal","icon--md")}</span>
          <p class="empty-state__title">${o(s.t("terminal.emptyTitle"))}</p>
          <p class="empty-state__text">${o(s.t("terminal.emptyHint"))}</p>
        </div>
      `;return}const u=c.map(d=>Ve(d,{selected:d.id===n,bookmarked:a.has(d.id),i18n:s,searchHighlight:e.search})).join("");this.#g.innerHTML=u,e.autoScroll&&!e.paused&&(this.#g.scrollTop=this.#g.scrollHeight)}#S(e){const t=this.#f();if(t===null)return;const s=this.#e.api.buildExportUrl(e,t),i=document.createElement("a");i.href=s,i.download=`facepay-logs.${e}`,i.rel="noopener noreferrer",document.body.appendChild(i),i.click(),i.remove()}}class zt extends S{#e;constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null)return;switch(s.dataset.action){case"activate-tab":{const a=s.dataset.tabId;a!==void 0&&this.#e.store.activateTab(a);break}case"close-tab":{e.stopPropagation();const a=s.dataset.tabId;a!==void 0&&this.#e.store.closeTab(a);break}case"add-tab":{const a=this.#e.store.get("tabs").length+1;this.#e.store.addTab({title:this.#e.i18n.t("terminal.defaultTabTitle",{num:a})});break}case"toggle-split":this.#e.store.toggleSplitView();break}}),this.own(this.#e.store.subscribe("tabs",()=>this.#t())),this.own(this.#e.store.subscribe("activeTabId",()=>this.#t())),this.own(this.#e.store.subscribe("secondaryTabId",()=>this.#t())),this.own(this.#e.store.subscribe("splitView",()=>this.#t())),this.own(this.#e.i18n.subscribe(()=>this.#t())),this.#t()}#t(){const{store:e,i18n:t}=this.#e,s=e.get("tabs"),i=e.get("activeTabId"),a=e.get("secondaryTabId"),n=e.get("splitView"),l=s.length>1,c=s.map(d=>{const p=d.id===i,h=n&&d.id===a,b=p?" is-active":"",f=d.service.length>0?`${d.title} · ${d.service}`:d.requestId.length>0?`${d.title} · ${d.requestId.slice(0,10)}`:d.title,y=d.bufferedCount>0?`<span class="tab-btn__count" title="${v(t.t("terminal.bufferedNotice",{count:d.bufferedCount}))}">+${d.bufferedCount}</span>`:h?'<span class="tab-btn__count">2</span>':"",T=l?`<span class="tab-btn__close" role="button" tabindex="0" data-action="close-tab" data-tab-id="${v(d.id)}" aria-label="${v(t.t("terminal.closeTab"))}">${g("i-x","icon--sm")}</span>`:"";return`
          <button
            type="button"
            class="tab-btn${b}"
            data-action="activate-tab"
            data-tab-id="${v(d.id)}"
            aria-selected="${p?"true":"false"}"
          >
            <span>${o(f)}</span>
            ${y}
            ${T}
          </button>
        `}).join(""),u=n?t.t("terminal.singleView"):t.t("terminal.splitView");this.root.innerHTML=`
      <div class="tab-strip" role="tablist">
        ${c}
        <button
          type="button"
          class="btn btn--sm btn--ghost"
          data-action="add-tab"
          title="${v(t.t("terminal.newTab"))}"
        >
          ${g("i-plus","icon--sm")}
          <span>${o(t.t("terminal.newTab"))}</span>
        </button>
      </div>

      <div class="terminal-tabs__actions">
        <button
          type="button"
          class="btn btn--sm${n?" is-active":""}"
          data-action="toggle-split"
          aria-pressed="${n?"true":"false"}"
        >
          ${g("i-columns","icon--sm")}
          <span>${o(u)}</span>
        </button>
      </div>
    `}}const Kt="terminal-split";class Jt extends S{#e;#t=null;#s=null;#a=null;#i=null;#r=null;#o=null;constructor(e,t){super(e),this.#e=t}onMount(){this.root.innerHTML=`
      <div class="terminal-layout">
        <div class="terminal-tabs" data-role="tab-bar"></div>
        <div class="terminal-panes" data-role="panes"></div>
      </div>
    `;const e=m("[data-role='tab-bar']",this.root);this.#s=m("[data-role='panes']",this.root),e!==null&&(this.#t=new zt(e,this.#e).mount()),this.own(this.#e.store.subscribe("activeTabId",()=>this.#n())),this.own(this.#e.store.subscribe("secondaryTabId",()=>this.#n())),this.own(this.#e.store.subscribe("splitView",()=>this.#n())),this.own(this.#e.store.subscribe("tabs",()=>this.#n())),this.own(this.#e.i18n.subscribe(()=>this.#c())),this.#n()}onDestroy(){this.#l(),this.#a?.destroy(),this.#a=null,this.#i?.destroy(),this.#i=null,this.#t?.destroy(),this.#t=null}#n(){if(this.#s===null)return;const e=this.#e.store.getActiveTab(),t=this.#e.store.get("splitView"),s=t?this.#e.store.getSecondaryTab():null,i=t&&s!==null&&s.id!==e.id;if(this.#s.classList.toggle("is-split",i),this.#s.classList.toggle("split-resizable",i),this.#a===null){const a=document.createElement("div");this.#s.appendChild(a),this.#a=new Me(a,this.#e,e.id,!0).mount()}else this.#a.setBinding(e.id,!0);if(i&&s!==null){if(this.#r===null){const a=document.createElement("div");a.className="split-gutter",a.setAttribute("data-split-gutter",""),a.setAttribute("tabindex","0"),this.#r=a,this.#c(),this.#s.appendChild(a)}if(this.#i===null){const a=document.createElement("div");this.#s.appendChild(a),this.#i=new Me(a,this.#e,s.id,!1).mount()}else this.#i.setBinding(s.id,!1),this.#r.nextElementSibling!==this.#i.root&&this.#s.insertBefore(this.#r,this.#i.root);this.#o===null&&(this.#o=new AbortController,ye.attach(this.#s,Kt,this.#e.layout,50,this.#o.signal))}else this.#l(),this.#i!==null&&(this.#i.root.remove(),this.#i.destroy(),this.#i=null),this.#s.style.removeProperty("--split-left")}#l(){this.#o?.abort(),this.#o=null,this.#r!==null&&(this.#r.remove(),this.#r=null)}#c(){if(this.#r===null)return;const e=this.#e.i18n.t("layout.dragToResize");this.#r.setAttribute("aria-label",e),this.#r.setAttribute("title",e)}}function Ut(r){const e=r.trim().toLowerCase();return e.includes("error")||e.includes("fail")||e.includes("spoof")||e.includes("decline")||e.includes("reject")||e.includes("blocked")?"error":e.includes("warn")||e.includes("ambiguous")?"warn":"ok"}function Gt(r,e,t){if(e!==void 0){const a=t.find(n=>n.from===e.node&&n.to===r.node||n.from===e.service&&n.to===r.service);if(a!==void 0&&a.protocol.trim().length>0)return a.protocol}const s=t.find(a=>a.to===r.node||a.to===r.service);if(s!==void 0&&s.protocol.trim().length>0)return s.protocol;const i=`${r.node} ${r.service}`.toLowerCase();return i.includes("gateway")||i.includes("android")?"HTTPS mTLS":i.includes("qdrant")||i.includes("postgres")||i.includes("storage")?"Qdrant / SQL":"NATS JetStream"}function Pe(r){const e=Date.parse(r);return Number.isFinite(e)?e:null}class Xt{static render(e,t){if(e.hops.length===0)return`<p class="text-muted">${o(t.t("pipeline.noHops"))}</p>`;const s=Pe(e.started_at),i=e.hops.map(u=>u.duration_ms!==null&&Number.isFinite(u.duration_ms)&&u.duration_ms>0?u.duration_ms:12),a=i.reduce((u,d)=>u+d,0),n=Math.max(e.total_duration_ms,a,1);let l=0;return`<div class="waterfall">${e.hops.map((u,d)=>{const p=d>0?e.hops[d-1]:void 0,h=i[d]??12;let b=l;const f=Pe(u.started_at);if(s!==null&&f!==null&&f>=s){const M=f-s;M<=n&&(b=M)}l=Math.max(l+h,b+h);const y=Math.max(0,Math.min(92,b/n*100)),T=h/n*100,_=Math.max(4,Math.min(100-y,T)),$=Ut(u.status),k=Gt(u,p,e.edges),N=u.duration_ms!==null&&Number.isFinite(u.duration_ms)?`${Math.round(u.duration_ms)} ms`:`~${Math.round(h)} ms`,I=`+${Math.round(b)} ms`;return`
        <div
          class="wf-item"
          data-action="filter-hop-service"
          data-service="${v(u.service)}"
          role="button"
          tabindex="0"
        >
          <div class="wf-item__head">
            <div class="wf-item__left">
              <span class="badge badge--neutral">#${d+1}</span>
              <span class="wf-item__service">${o(u.service)}</span>
              <span class="badge badge--${$}">${o(u.operation)}</span>
              <span class="wf-item__msg">${o(u.summary)}</span>
            </div>
            <div class="wf-item__right">
              <span class="wf-protocol">${o(k)}</span>
              <span class="text-mono text-muted">${o(I)}</span>
              <span class="wf-duration">${o(N)}</span>
            </div>
          </div>
          <div class="wf-track" aria-label="${v(`${u.service} ${N}`)}">
            <div
              class="wf-bar wf-bar--${$}"
              style="left: ${y.toFixed(2)}%; width: ${_.toFixed(2)}%;"
            ></div>
          </div>
        </div>
      `}).join("")}</div>`}}const Yt="traces:",Y="traces:summary",Q="traces:related-logs",Qt="traces-split",Zt=34;class es extends S{#e;#t="";#s=new Map;#a=null;#i=null;#r=null;#o=null;#n=null;#l="";constructor(e,t){super(e),this.#e=t}onMount(){this.on(this.root,"input",e=>{const t=e.target;t instanceof HTMLInputElement&&t.dataset.role==="trace-search"&&(this.#t=t.value,this.#d())}),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action]");if(s==null||X(s,e,this.#e.layout))return;switch(s.dataset.action){case"select-trace":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&(this.#e.store.set("selectedTraceId",a),this.#m(a));break}case"open-trace-logs":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&this.#e.store.openTraceInTerminal(a);break}case"replay-pipeline":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&(this.#e.store.setActiveView("pipeline"),this.#e.bus.emit("pipeline:animate",{requestId:a}));break}case"export-trace":{const a=s.dataset.requestId;a!==void 0&&a.length>0&&this.#v(a);break}case"filter-hop-service":{const a=s.dataset.service;a!==void 0&&a.length>0&&this.#e.store.openServiceInTerminal(a);break}case"toggle-bookmark":{e.stopPropagation();const a=s.dataset.logId,n=a!==void 0?Number(a):Number.NaN;Number.isFinite(n)&&this.#e.store.toggleBookmark(n);break}case"open-trace":{e.stopPropagation();const a=s.dataset.requestId;a!==void 0&&a.length>0&&this.#e.store.set("selectedTraceId",a);break}case"inspect-log":{const a=s.dataset.logId,n=a!==void 0?Number(a):Number.NaN;Number.isFinite(n)&&this.#e.store.openLogInspector(n);break}}}),this.own(this.#e.store.subscribe("traces",()=>{this.#e.store.get("activeView")==="traces"&&(this.#d(),this.#u())})),this.own(this.#e.store.subscribe("selectedTraceId",e=>{this.#e.store.get("activeView")==="traces"&&(this.#d(),this.#u(),e!==null&&this.#m(e))})),this.own(this.#e.store.subscribe("entries",()=>{this.#e.store.get("activeView")==="traces"&&this.#u()})),this.own(this.#e.store.subscribe("bookmarks",()=>{this.#e.store.get("activeView")==="traces"&&this.#u()})),this.own(this.#e.store.subscribe("activeView",e=>{if(e==="traces"){this.#d(),this.#u();const t=this.#e.store.get("selectedTraceId");t!==null&&this.#m(t)}})),this.own(this.#e.i18n.subscribe(()=>{this.#p(),this.#d(),this.#u()})),this.own(this.#e.layout.subscribe(()=>{const e=this.#c();e!==this.#l&&(this.#l=e,this.#e.store.get("activeView")==="traces"&&this.#u())})),this.#l=this.#c(),this.#p(),this.#d(),this.#u()}onDestroy(){this.#n?.abort(),this.#n=null}#c(){const{layout:e}=this.#e;return`${e.isDismissed(Y)?"1":"0"}:${e.isDismissed(Q)?"1":"0"}`}#p(){this.#n?.abort(),this.#n=null;const{i18n:e,layout:t}=this.#e;this.root.innerHTML=`
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${o(e.t("traces.title"))}</h1>
          <p class="view-header__subtitle">${o(e.t("traces.subtitle"))}</p>
        </div>
      </header>

      <div class="traces-layout split-resizable" data-role="traces-split">
        <aside class="panel traces-list-panel">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${o(e.t("drawer.fieldRequestId"))}</span>
              <h2 class="panel__title">${o(e.t("traces.listTitle"))}</h2>
            </div>
          </div>
          <div class="traces-list-search">
            <input
              type="search"
              data-role="trace-search"
              placeholder="${v(e.t("terminal.requestIdPlaceholder"))}"
              value="${v(this.#t)}"
              autocomplete="off"
              spellcheck="false"
            />
          </div>
          <div class="traces-list" data-role="traces-list"></div>
        </aside>

        ${Ue(e)}

        <section class="traces-detail" data-role="traces-detail"></section>
      </div>
    `,this.#i=m("[data-role='traces-list']",this.root),this.#r=m("[data-role='traces-detail']",this.root),this.#o=m("[data-role='trace-search']",this.root),this.#o!==null&&(this.#o.value=this.#t);const s=m("[data-role='traces-split']",this.root);s!==null&&(this.#n=new AbortController,ye.attach(s,Qt,t,Zt,this.#n.signal))}#d(){if(this.#i===null)return;const{store:e,i18n:t}=this.#e,s=e.get("traces"),i=e.get("selectedTraceId"),a=this.#t.trim().toLowerCase(),n=a.length===0?s:s.filter(l=>`${l.request_id} ${l.flow_kind} ${l.status} ${l.outcome??""} ${l.current_node}`.toLowerCase().includes(a));if(n.length===0){this.#i.innerHTML=`
        <div class="empty-state">
          <span class="empty-state__icon">${g("i-activity","icon--md")}</span>
          <p class="empty-state__text">${o(t.t("traces.emptyList"))}</p>
        </div>
      `;return}this.#i.innerHTML=n.map(l=>{const c=l.request_id===i,u=te(l.status,l.outcome),d=l.outcome??l.status,p=Array.from(new Set(l.hops.map(h=>h.service))).slice(0,4).map(h=>`<span class="badge badge--neutral">${o(h)}</span>`).join("");return`
          <article
            class="trace-card${c?" is-selected":""}"
            data-action="select-trace"
            data-request-id="${v(l.request_id)}"
            role="button"
            tabindex="0"
          >
            <div class="trace-card__head">
              <span class="trace-card__id">${o(l.request_id)}</span>
              <span class="${u}">${o(d)}</span>
            </div>
            <div class="trace-card__services">
              <span class="badge badge--info">${o(l.flow_kind)}</span>
              ${p}
            </div>
            <div class="trace-card__meta">
              <span>${o(t.t("traces.hopsCount",{count:l.hops.length}))}</span>
              <span>${Math.round(l.total_duration_ms)} ms</span>
            </div>
          </article>
        `}).join("")}#u(){if(this.#r===null)return;const{store:e,i18n:t}=this.#e,s=e.getSelectedTrace();if(s===null){this.#r.innerHTML=`
        <div class="panel">
          <div class="panel__body">
            <div class="empty-state">
              <span class="empty-state__icon">${g("i-activity","icon--md")}</span>
              <p class="empty-state__title">${o(t.t("traces.detailTitle"))}</p>
              <p class="empty-state__text">${o(t.t("traces.selectHint"))}</p>
            </div>
          </div>
        </div>
      `;return}const i=this.#h(s),a=e.get("bookmarks"),n=e.get("selectedLogId"),l=te(s.status,s.outcome),c=i.length===0?`
          <div class="empty-state">
            <p class="empty-state__text">${o(t.t("traces.noRelatedLogs"))}</p>
          </div>
        `:i.map(f=>Ve(f,{selected:f.id===n,bookmarked:a.has(f.id),i18n:t})).join(""),{layout:u}=this.#e,d=!u.isDismissed(Y),p=!u.isDismissed(Q),h=d?`
        <section class="panel" data-tile-id="${v(Y)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${o(s.flow_kind.toUpperCase())}</span>
              <h2 class="panel__title">${o(s.request_id)}</h2>
            </div>
            <div class="panel__actions">
              <button
                type="button"
                class="btn btn--sm btn--primary"
                data-action="replay-pipeline"
                data-request-id="${v(s.request_id)}"
              >
                ${g("i-play","icon--sm")}
                <span>${o(t.t("traces.replayInPipeline"))}</span>
              </button>
              <button
                type="button"
                class="btn btn--sm"
                data-action="open-trace-logs"
                data-request-id="${v(s.request_id)}"
              >
                ${g("i-terminal","icon--sm")}
                <span>${o(t.t("traces.openLogs"))}</span>
              </button>
              <button
                type="button"
                class="btn btn--sm"
                data-action="export-trace"
                data-request-id="${v(s.request_id)}"
              >
                ${g("i-download","icon--sm")}
                <span>${o(t.t("terminal.exportJsonl"))}</span>
              </button>
              ${D(Y,t)}
            </div>
          </div>
          <div class="panel__body">
            <div class="trace-summary-grid">
              <div class="trace-summary-cell">
                <span class="trace-summary-cell__label">${o(t.t("traces.outcome"))}</span>
                <span class="trace-summary-cell__value"><span class="${l}">${o(s.outcome??s.status)}</span></span>
              </div>
              <div class="trace-summary-cell">
                <span class="trace-summary-cell__label">${o(t.t("traces.duration"))}</span>
                <span class="trace-summary-cell__value">${Math.round(s.total_duration_ms)} ms</span>
              </div>
              <div class="trace-summary-cell">
                <span class="trace-summary-cell__label">${o(t.t("traces.currentNode"))}</span>
                <span class="trace-summary-cell__value">${o(s.current_node)}</span>
              </div>
              <div class="trace-summary-cell">
                <span class="trace-summary-cell__label">${o(t.t("traces.startedAt"))}</span>
                <span class="trace-summary-cell__value">${o(se(s.started_at))}</span>
              </div>
            </div>
          </div>
        </section>
      `:"",b=p?`
        <section class="panel" data-tile-id="${v(Q)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${o(t.t("traces.relatedLogsTitle"))}</span>
              <h2 class="panel__title">${o(t.t("traces.relatedLogsTitle"))}</h2>
            </div>
            <div class="panel__actions">
              <span class="badge badge--neutral">${i.length}</span>
              ${D(Q,t)}
            </div>
          </div>
          <div class="panel__body panel__body--flush">
            <div role="list">${c}</div>
          </div>
        </section>
      `:"";this.#r.innerHTML=`
      ${G(Yt,u,t)}
      ${h}

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${o(t.t("traces.detailTitle"))}</span>
            <h2 class="panel__title">${o(t.t("traces.timelineTitle"))}</h2>
          </div>
          <span class="badge badge--info">${o(t.t("traces.hopsCount",{count:s.hops.length}))}</span>
        </div>
        <div class="panel__body">
          ${Xt.render(s,t)}
        </div>
      </section>

      ${b}
    `}#h(e){const t=this.#e.store.get("entries").filter(s=>s.request_id===e.request_id);return t.length>0?t:this.#s.get(e.request_id)??[]}async#m(e){if(!(this.#e.store.get("entries").some(s=>s.request_id===e)||this.#s.has(e)||this.#a===e)){this.#a=e;try{const s=await this.#e.api.getTraceDetail(e,this.#e.signal);this.#s.set(e,s.entries),this.#e.store.get("selectedTraceId")===e&&this.#u()}catch{}finally{this.#a===e&&(this.#a=null)}}}#v(e){const t={id:"trace-export",title:e,category:"all",service:"",level:"ALL",search:"",requestId:e,file:"",paused:!1,autoScroll:!1,bookmarksOnly:!1,bufferedCount:0},s=this.#e.api.buildExportUrl("jsonl",t),i=document.createElement("a");i.href=s,i.download=`trace-${e}.jsonl`,i.rel="noopener noreferrer",document.body.appendChild(i),i.click(),i.remove()}}function ts(r){const e=String(r.getUTCHours()).padStart(2,"0"),t=String(r.getUTCMinutes()).padStart(2,"0"),s=String(r.getUTCSeconds()).padStart(2,"0");return`${e}:${t}:${s} UTC`}class ss extends S{#e;#t;#s=null;#a=null;#i=null;#r=null;constructor(e,t,s){super(e),this.#e=t,this.#t=s}onMount(){this.#s=m("#status-entries",this.root),this.#a=m("#status-traces",this.root),this.#i=m("#status-outdir",this.root),this.#r=m("#status-clock",this.root),this.own(this.#e.subscribe("entries",()=>this.#o())),this.own(this.#e.subscribe("traces",()=>this.#o())),this.own(this.#e.subscribe("outDirectory",()=>this.#n())),this.own(this.#t.subscribe(()=>this.#o()));const e=setInterval(()=>{this.#l()},1e3);this.own(()=>clearInterval(e)),this.#o(),this.#n(),this.#l()}#o(){const e=this.#e.get("entries").length,t=this.#e.get("traces").length;this.#s!==null&&(this.#s.textContent=`${e} ${this.#t.t("topbar.entries")}`),this.#a!==null&&(this.#a.textContent=`${t} ${this.#t.t("topbar.traces")}`)}#n(){if(this.#i===null)return;const e=this.#e.get("outDirectory").trim(),t=e.length===0?"out/":e.endsWith("/")?e:`${e}/`;this.#i.textContent=t,this.#i.title=t}#l(){this.#r!==null&&(this.#r.textContent=ts(new Date))}}const is=5,as=180;function rs(r){switch(r){case"ok":return"i-check-circle";case"warn":case"error":return"i-alert-triangle";case"info":return"i-activity"}}class ns extends S{#e;#t=new Map;#s=new Map;constructor(e,t){super(e),this.#e=t}onMount(){this.own(this.#e.subscribe(e=>{e.type==="push"?this.#a(e.toast):e.type==="dismiss"?this.#i(e.id):this.#o()})),this.on(this.root,"click",e=>{const s=(e.target instanceof Element?e.target:null)?.closest("[data-action='dismiss-toast']");if(s==null)return;const i=s.dataset.toastId,a=i!==void 0?Number(i):Number.NaN;Number.isFinite(a)&&this.#i(a)})}onDestroy(){this.#o()}#a(e){for(;this.#t.size>=is;){const s=this.#t.keys().next().value;if(s===void 0)break;this.#r(s)}const t=document.createElement("div");if(t.className=`toast toast--${e.kind}`,t.setAttribute("role",e.kind==="error"?"alert":"status"),t.dataset.toastId=String(e.id),t.innerHTML=`
      ${g(rs(e.kind),"icon--sm")}
      <span>${o(e.message)}</span>
      <button type="button" class="btn btn--ghost btn--icon btn--sm" data-action="dismiss-toast" data-toast-id="${e.id}" aria-label="Dismiss">
        ${g("i-x","icon--sm")}
      </button>
    `,this.root.appendChild(t),this.#t.set(e.id,t),e.durationMs>0){const s=setTimeout(()=>{this.#i(e.id)},e.durationMs);this.#s.set(e.id,s)}}#i(e){const t=this.#s.get(e);t!==void 0&&(clearTimeout(t),this.#s.delete(e));const s=this.#t.get(e);if(s===void 0)return;s.classList.add("is-leaving");const i=setTimeout(()=>{this.#r(e)},as);this.#s.set(e,i)}#r(e){const t=this.#s.get(e);t!==void 0&&(clearTimeout(t),this.#s.delete(e));const s=this.#t.get(e);s!==void 0&&(s.remove(),this.#t.delete(e))}#o(){for(const e of this.#s.values())clearTimeout(e);this.#s.clear();for(const e of this.#t.values())e.remove();this.#t.clear()}}class os{#e=new Map;emit(e,t){const s=this.#e.get(e);if(s!==void 0)for(const i of[...s])i(t)}on(e,t){let s=this.#e.get(e);s===void 0&&(s=new Set,this.#e.set(e,s));const i=t;return s.add(i),()=>{s.delete(i),s.size===0&&this.#e.delete(e)}}clear(){this.#e.clear()}}class ls extends Error{status;endpoint;constructor(e,t,s){super(s),this.name="ApiError",this.status=t,this.endpoint=e}}class _e{#e;#t;constructor(e="",t){this.#e=e.replace(/\/+$/,""),this.#t=t??((s,i)=>globalThis.fetch(s,i))}getStatus(e){return this.#s("/api/v1/status",{method:"GET"},e)}getLogs(e,t){const s=new URLSearchParams;e!==void 0&&(e.category!==void 0&&e.category!=="all"&&s.set("category",e.category),e.service!==void 0&&e.service.trim().length>0&&s.set("service",e.service.trim()),e.level!==void 0&&e.level!=="ALL"&&s.set("level",e.level),e.requestId!==void 0&&e.requestId.trim().length>0&&s.set("request_id",e.requestId.trim()),e.search!==void 0&&e.search.trim().length>0&&s.set("search",e.search.trim()),e.file!==void 0&&e.file.trim().length>0&&s.set("file",e.file.trim()),e.limit!==void 0&&e.limit>0&&s.set("limit",String(Math.floor(e.limit))),e.afterId!==void 0&&e.afterId>0&&s.set("after_id",String(Math.floor(e.afterId))));const i=s.toString(),a=i.length>0?`/api/v1/logs?${i}`:"/api/v1/logs";return this.#s(a,{method:"GET"},t)}getTraces(e){return this.#s("/api/v1/traces",{method:"GET"},e)}getTraceDetail(e,t){const s=encodeURIComponent(e);return this.#s(`/api/v1/traces/${s}`,{method:"GET"},t)}getFiles(e){return this.#s("/api/v1/files",{method:"GET"},e)}getLogLevel(e){return this.#s("/api/v1/log-level",{method:"GET"},e)}setLogLevel(e,t="both",s){return this.#s("/api/v1/log-level",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({level:e,scope:t})},s)}setRuntimeEnabled(e,t){return this.#s("/api/v1/toggle",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({enabled:e})},t)}simulate(e,t){return this.#s("/api/v1/simulate",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({scenario:e})},t)}clearSimulation(e){return this.#s("/api/v1/simulate/clear",{method:"POST",headers:{"Content-Type":"application/json"}},e)}buildExportUrl(e,t){const s=new URLSearchParams;return s.set("format",e),t.category!=="all"&&s.set("category",t.category),t.service.trim().length>0&&t.service.trim().toLowerCase()!=="all"&&s.set("service",t.service.trim()),t.level!=="ALL"&&s.set("level",t.level),t.requestId.trim().length>0&&s.set("request_id",t.requestId.trim()),t.search.trim().length>0&&s.set("search",t.search.trim()),t.file.trim().length>0&&s.set("file",t.file.trim()),`${this.#e}/api/v1/export?${s.toString()}`}async#s(e,t,s){const i=`${this.#e}${e}`,a=s===void 0?{...t,cache:"no-store"}:{...t,cache:"no-store",signal:s},n=await this.#t(i,a);if(!n.ok){const l=await _e.#a(n);throw new ls(e,n.status,l)}return await n.json()}static async#a(e){try{const t=await e.text();if(t.trim().length===0)return`HTTP ${e.status} ${e.statusText}`.trim();try{const s=JSON.parse(t);if(typeof s.error=="string"&&s.error.trim().length>0)return s.error}catch{}return t.slice(0,200)}catch{return`HTTP ${e.status}`}}}const Fe="facepay.terminal.layout.v1",cs=22,ds=78;function pe(r,e=50){const t=Number.isFinite(r)?r:e,s=Math.min(ds,Math.max(cs,t));return Math.round(s*10)/10}class us{#e;#t=new Set;#s=new Set;#a=new Map;#i=new Set;constructor(e){this.#e=e,this.#r()}dismissTile(e){const t=e.trim();t.length===0||this.#t.has(t)||(this.#t.add(t),this.#o(),this.#n())}isDismissed(e){return this.#t.has(e)}hiddenCountForPrefix(e){let t=0;for(const s of this.#t)s.startsWith(e)&&(t+=1);return t}restoreByPrefix(e){let t=!1;for(const s of Array.from(this.#t))s.startsWith(e)&&(this.#t.delete(s),t=!0);t&&(this.#o(),this.#n())}toggleWideTile(e){const t=e.trim();t.length!==0&&(this.#s.has(t)?this.#s.delete(t):this.#s.add(t),this.#o(),this.#n())}isWideTile(e){return this.#s.has(e)}getSplitRatio(e,t){const s=this.#a.get(e);return s!==void 0?s:pe(t)}setSplitRatio(e,t){const s=e.trim();if(s.length===0)return;const i=pe(t);this.#a.get(s)!==i&&(this.#a.set(s,i),this.#o(),this.#n())}subscribe(e){return this.#i.add(e),()=>{this.#i.delete(e)}}#r(){const e=this.#e.read(Fe);if(!(e===null||e.trim().length===0))try{const t=JSON.parse(e);if(typeof t!="object"||t===null)return;if(Array.isArray(t.dismissed))for(const s of t.dismissed)typeof s=="string"&&s.trim().length>0&&this.#t.add(s);if(Array.isArray(t.wide))for(const s of t.wide)typeof s=="string"&&s.trim().length>0&&this.#s.add(s);if(typeof t.splits=="object"&&t.splits!==null&&!Array.isArray(t.splits))for(const[s,i]of Object.entries(t.splits))typeof i=="number"&&Number.isFinite(i)&&this.#a.set(s,pe(i))}catch{}}#o(){const e={};for(const[s,i]of this.#a)e[s]=i;const t={dismissed:Array.from(this.#t),wide:Array.from(this.#s),splits:e};this.#e.write(Fe,JSON.stringify(t))}#n(){for(const e of Array.from(this.#i))e()}}class ps{#e;#t=new Map;#s=new Set;constructor(e){this.#e={...e}}get snapshot(){return this.#e}get(e){return this.#e[e]}set(e,t){const s=this.#e[e];Object.is(s,t)||(this.#e={...this.#e,[e]:t},this.#a(e,t,s),this.#i())}update(e){const t=[],s={...this.#e};for(const i of Object.keys(e)){if(!Object.prototype.hasOwnProperty.call(e,i))continue;const a=e[i],n=this.#e[i];Object.is(n,a)||(s[i]=a,t.push({key:i,next:a,prev:n}))}if(t.length!==0){this.#e=s;for(const i of t)this.#a(i.key,i.next,i.prev);this.#i()}}subscribe(e,t,s){let i=this.#t.get(e);i===void 0&&(i=new Set,this.#t.set(e,i));const a=t;if(i.add(a),s?.immediate===!0){const n=this.#e[e];t(n,n)}return()=>{i.delete(a),i.size===0&&this.#t.delete(e)}}subscribeAny(e){return this.#s.add(e),()=>{this.#s.delete(e)}}#a(e,t,s){const i=this.#t.get(e);if(i!==void 0)for(const a of[...i])a(t,s)}#i(){for(const e of[...this.#s])e()}}const De=6e3,hs={local:"important",docker:"important",local_source:"default",docker_source:"default"},ms={nodes:[],links:[]};function Ge(){const r={};for(const e of x)r[e.id]={count:0,errorCount:0,warnCount:0,lastLatencyMs:null,status:"idle",lastSeenAt:null};return r}function Z(r,e,t){return{id:r,title:t?.title??e,category:t?.category??"all",service:t?.service??"",level:t?.level??"ALL",search:t?.search??"",requestId:t?.requestId??"",file:t?.file??"",paused:t?.paused??!1,autoScroll:t?.autoScroll??!0,bookmarksOnly:t?.bookmarksOnly??!1,bufferedCount:t?.bufferedCount??0}}function vs(r,e,t){return t>0?"error":e>0?"warn":r>0?"ok":"idle"}function he(r,e){return r===null?e:e===null||r>=e?r:e}function me(r,e){const t=new Map;for(const a of x)t.set(a.id,{count:0,errorCount:0,warnCount:0,lastLatencyMs:null,lastSeenAt:null});for(const a of r){const n=fe(a.node,a.service,a.message);if(n===null)continue;const l=t.get(n);if(l===void 0)continue;l.count+=1;const c=F.severityRank(a.level);c>=4?l.errorCount+=1:c===3&&(l.warnCount+=1),a.duration_ms!==null&&(l.lastLatencyMs=a.duration_ms),l.lastSeenAt=he(l.lastSeenAt,a.timestamp)}const s=new Map;for(const a of e.nodes){const n=fe(a.id,a.label,a.role);if(n===null)continue;const l=s.get(n)??{count:0,errorCount:0,warnCount:0,latencyMs:null,lastSeenAt:null};l.count+=a.requests_processed,l.errorCount+=a.error_count,l.warnCount+=a.warn_count,a.avg_latency_ms>0&&(l.latencyMs=l.latencyMs===null?a.avg_latency_ms:Math.max(l.latencyMs,a.avg_latency_ms)),l.lastSeenAt=he(l.lastSeenAt,a.last_seen_at),s.set(n,l)}const i=Ge();for(const a of x){const n=t.get(a.id),l=s.get(a.id),c=Math.max(n?.count??0,l?.count??0),u=Math.max(n?.errorCount??0,l?.errorCount??0),d=Math.max(n?.warnCount??0,l?.warnCount??0),p=n?.lastLatencyMs??l?.latencyMs??null,h=he(n?.lastSeenAt??null,l?.lastSeenAt??null);i[a.id]={count:c,errorCount:u,warnCount:d,lastLatencyMs:p,status:vs(c,d,u),lastSeenAt:h}}return i}function ee(r){let e=0,t=0;for(const s of r){const i=F.severityRank(s.level);i>=4?e+=1:i===3&&(t+=1)}return{errorCount:e,warnCount:t}}class gs extends ps{#e=2;constructor(){const e=Z("tab-1","Stream #1");super({activeView:"overview",connection:"polling",runtimeEnabled:!0,logLevel:hs,outDirectory:"out",entries:[],traces:[],topology:ms,files:[],parsers:[],categories:[],services:[],tabs:[e],activeTabId:e.id,secondaryTabId:null,splitView:!1,bookmarks:new Set,selectedTraceId:null,selectedLogId:null,drawerOpen:!1,nodeMetrics:Ge(),errorCount:0,warnCount:0,latestId:0})}getActiveTab(){const e=this.get("activeTabId"),t=this.get("tabs"),s=t.find(a=>a.id===e);if(s!==void 0)return s;const i=t[0];return i!==void 0?i:Z("tab-1","Stream #1")}getSecondaryTab(){const e=this.get("secondaryTabId");return e===null?null:this.getTab(e)}getTab(e){return this.get("tabs").find(t=>t.id===e)??null}getSelectedLog(){const e=this.get("selectedLogId");return e===null?null:this.get("entries").find(t=>t.id===e)??null}getSelectedTrace(){const e=this.get("selectedTraceId");return e===null?null:this.get("traces").find(t=>t.request_id===e)??null}setConnection(e){this.set("connection",e)}setRuntimeEnabled(e){const t=this.get("connection"),s=e?t==="paused"?"polling":t:"paused";this.update({runtimeEnabled:e,connection:s})}setLogLevel(e){this.set("logLevel",e)}ingestEntries(e,t=!1){if(e.length===0&&!t)return 0;const s=t?[]:this.get("entries"),i=new Map;for(const f of s)i.set(f.id,f);let a=0;for(const f of e)i.has(f.id)||(a+=1),i.set(f.id,f);const n=Array.from(i.values()).sort((f,y)=>f.id-y.id),l=n.length>De?n.slice(n.length-De):n;let c=this.get("latestId");const u=l[l.length-1];u!==void 0&&u.id>c&&(c=u.id);const{errorCount:d,warnCount:p}=ee(l),h=me(l,this.get("topology"));let b=this.get("tabs");return!t&&a>0&&b.some(y=>y.paused)&&(b=b.map(y=>y.paused?{...y,bufferedCount:y.bufferedCount+a}:y)),this.update({entries:l,latestId:c,errorCount:d,warnCount:p,nodeMetrics:h,tabs:b}),a}setStatus(e){const t=this.get("connection"),s=e.enabled?t==="paused"?"polling":t:"paused";this.update({runtimeEnabled:e.enabled,connection:s,logLevel:e.log_level,outDirectory:e.out_directory,categories:e.categories,services:e.services,parsers:e.parsers,errorCount:Math.max(e.error_count,ee(this.get("entries")).errorCount),warnCount:Math.max(e.warn_count,ee(this.get("entries")).warnCount)})}setTraces(e,t){const s=this.get("selectedTraceId"),a=s!==null&&e.some(n=>n.request_id===s)?s:e[0]?.request_id??null;this.update({traces:e,topology:t,selectedTraceId:a,nodeMetrics:me(this.get("entries"),t)})}setFiles(e){this.set("files",e)}setActiveView(e){this.set("activeView",e)}addTab(e){const t=this.#e;this.#e+=1;const s=Z(`tab-${t}`,`Stream #${t}`,e),i=[...this.get("tabs"),s];return this.update({tabs:i,activeTabId:s.id}),s}closeTab(e){const t=this.get("tabs");if(t.length<=1)return;const s=t.findIndex(d=>d.id===e);if(s===-1)return;const i=t.filter(d=>d.id!==e),a=i[Math.min(s,i.length-1)]??i[0];if(a===void 0)return;const n=this.get("activeTabId"),l=n===e?a.id:n;let c=this.get("secondaryTabId"),u=this.get("splitView");c===e?(c=(i.find(p=>p.id!==l)??null)?.id??null,c===null&&(u=!1)):c===l&&(c=(i.find(p=>p.id!==l)??null)?.id??null,c===null&&(u=!1)),this.update({tabs:i,activeTabId:l,secondaryTabId:c,splitView:u})}activateTab(e){if(!this.get("tabs").some(i=>i.id===e))return;const s=this.get("secondaryTabId");if(this.get("splitView")&&s===e){const i=this.get("activeTabId");this.update({activeTabId:e,secondaryTabId:i!==e?i:null});return}this.set("activeTabId",e)}setSecondaryTab(e){if(e===null){this.update({secondaryTabId:null,splitView:!1});return}this.get("tabs").some(t=>t.id===e)&&this.set("secondaryTabId",e)}updateTab(e,t){const s=this.get("tabs");let i=!1;const a=s.map(n=>{if(n.id!==e)return n;i=!0;const l=n.paused&&t.paused===!1;return{...n,...t,bufferedCount:l?0:t.bufferedCount??n.bufferedCount}});i&&this.set("tabs",a)}toggleSplitView(){if(this.get("splitView")){this.set("splitView",!1);return}const t=this.get("tabs"),s=this.get("activeTabId"),i=t.find(l=>l.id!==s);if(i!==void 0){this.update({splitView:!0,secondaryTabId:i.id});return}const a=this.#e;this.#e+=1;const n=Z(`tab-${a}`,`Stream #${a}`);this.update({tabs:[...t,n],splitView:!0,secondaryTabId:n.id})}toggleBookmark(e){const t=new Set(this.get("bookmarks"));let s;return t.has(e)?(t.delete(e),s=!1):(t.add(e),s=!0),this.set("bookmarks",t),s}openTrace(e){this.update({selectedTraceId:e,activeView:"traces"})}openLogInspector(e){this.update({selectedLogId:e,drawerOpen:!0})}closeInspector(){this.set("drawerOpen",!1)}openServiceInTerminal(e){const t=this.getActiveTab();this.updateTab(t.id,{category:"all",service:e,file:"",requestId:"",paused:!1,bufferedCount:0}),this.setActiveView("terminal")}openFileInTerminal(e){const t=this.getActiveTab();this.updateTab(t.id,{category:"all",service:"",file:e,requestId:"",paused:!1,bufferedCount:0}),this.setActiveView("terminal")}openTraceInTerminal(e){const t=this.getActiveTab();this.updateTab(t.id,{category:"all",service:"",file:"",requestId:e,paused:!1,bufferedCount:0}),this.setActiveView("terminal")}clearSimulatedEntries(){const e=this.get("entries").filter(n=>!n.simulated),{errorCount:t,warnCount:s}=ee(e),i=this.get("selectedLogId"),a=i!==null&&e.some(n=>n.id===i);this.update({entries:e,errorCount:t,warnCount:s,nodeMetrics:me(e,this.get("topology")),selectedLogId:a?i:null,drawerOpen:a?this.get("drawerOpen"):!1})}}const fs=2500,bs=3e3,ws=1e3;class K{#e;#t;#s;#a;#i;#r;#o;#n;#l=null;#c=null;#p=null;#d=null;#u=null;#h=!1;#m=!1;#v=!1;constructor(e,t,s){this.#e=e,this.#t=t,this.#s=s?.pollIntervalMs??fs,this.#a=s?.reconnectDelayMs??bs,this.#i=s?.streamUrl??"/api/v1/stream",this.#r=s?.initialLogLimit??ws,this.#o=s?.onConnectionChange,this.#n=s?.onError}start(){this.#h||(this.#h=!0,this.#u=new AbortController,this.refreshAll(),this.#w(),this.#c=setInterval(()=>{this.pollIncremental()},this.#s))}stop(){this.#h=!1,this.#m=!1,this.#c!==null&&(clearInterval(this.#c),this.#c=null),this.#p!==null&&(clearTimeout(this.#p),this.#p=null),this.#d!==null&&(clearTimeout(this.#d),this.#d=null),this.#g(),this.#u!==null&&(this.#u.abort(),this.#u=null)}async refreshAll(){const e=this.#u?.signal;try{const[t,s,i,a]=await Promise.all([this.#e.getStatus(e),this.#e.getLogs({limit:this.#r},e),this.#e.getTraces(e),this.#e.getFiles(e)]);this.#t.setStatus(t),this.#t.ingestEntries(s.entries,!0),this.#t.setTraces(i.traces,i.topology),this.#t.setFiles(a.files),this.#b(!0)}catch(t){if(K.#_(t))return;this.#y("offline"),this.#n?.(t)}}async pollIncremental(){if(!this.#h||this.#v)return;this.#v=!0;const e=this.#u?.signal;try{const t=this.#t.get("latestId"),[s,i,a]=await Promise.all([this.#e.getStatus(e),this.#e.getLogs({afterId:t,limit:500},e),this.#e.getTraces(e)]);this.#t.setStatus(s),i.entries.length>0&&this.#t.ingestEntries(i.entries,!1),this.#t.setTraces(a.traces,a.topology),this.#b(!0)}catch(t){if(K.#_(t))return;this.#y("offline"),this.#n?.(t)}finally{this.#v=!1}}#w(){if(!this.#h||typeof EventSource>"u")return;this.#g();const e=new EventSource(this.#i);this.#l=e,e.onopen=()=>{this.#m=!0,this.#b(!0)},e.onerror=()=>{this.#m=!1,this.#g(),this.#b(!0),this.#h&&this.#p===null&&(this.#p=setTimeout(()=>{this.#p=null,this.#w()},this.#a))};const t=s=>{this.#f(s.type,s.data)};e.onmessage=t,e.addEventListener("entries",t),e.addEventListener("simulation",t),e.addEventListener("cleared",t),e.addEventListener("log",t)}#g(){this.#l!==null&&(this.#l.close(),this.#l=null)}#f(e,t){if(t.trim().length===0)return;let s;try{s=JSON.parse(t)}catch{return}if(e==="cleared"||s.kind==="cleared"){this.#t.clearSimulatedEntries(),this.#$();return}Array.isArray(s.new_entries)&&s.new_entries.length>0&&(this.#t.ingestEntries(s.new_entries,!1),this.#$())}#$(){this.#d!==null||!this.#h||(this.#d=setTimeout(()=>{this.#d=null,this.#T()},250))}async#T(){const e=this.#u?.signal;try{const[t,s,i]=await Promise.all([this.#e.getStatus(e),this.#e.getTraces(e),this.#e.getFiles(e)]);this.#t.setStatus(t),this.#t.setTraces(s.traces,s.topology),this.#t.setFiles(i.files)}catch(t){K.#_(t)||this.#n?.(t)}}#b(e){let t;e?this.#t.get("runtimeEnabled")?this.#m?t="live":t="polling":t="paused":t="offline",this.#y(t)}#y(e){this.#t.get("connection")!==e&&(this.#t.setConnection(e),this.#o?.(e))}static#_(e){return e instanceof Error&&e.name==="AbortError"}}const Ne="facepay-log-terminal-theme";function ys(r){return r==="dark"||r==="light"}class _s{#e;#t=new Set;#s;constructor(e=new U,t="dark"){this.#e=e;const s=this.#e.read(Ne);this.#s=s!==null&&ys(s)?s:t,this.#a()}get theme(){return this.#s}setTheme(e){if(this.#s!==e){this.#s=e,this.#e.write(Ne,e),this.#a();for(const t of[...this.#t])t(e)}}toggle(){const e=this.#s==="dark"?"light":"dark";return this.setTheme(e),e}subscribe(e){return this.#t.add(e),()=>{this.#t.delete(e)}}#a(){typeof document<"u"&&document.documentElement!==null&&(document.documentElement.dataset.theme=this.#s)}}const Ts=3800;class $s{#e=new Set;#t=1;show(e,t="info",s=Ts){const i=this.#t;this.#t+=1;const a={id:i,message:e,kind:t,durationMs:s};return this.#s({type:"push",toast:a}),i}dismiss(e){this.#s({type:"dismiss",id:e})}clear(){this.#s({type:"clear"})}subscribe(e){return this.#e.add(e),()=>{this.#e.delete(e)}}#s(e){for(const t of[...this.#e])t(e)}}const Ss=new Set(["overview","services","pipeline","terminal","traces","files","settings"]);function Oe(r){const e=r.replace(/^#\/?/,"").trim().toLowerCase();return Ss.has(e)?e:null}class ks{#e;#t;#s=null;#a=null;#i=!1;constructor(e,t=document){this.#e=e,this.#t=t}start(){if(this.#i)return;this.#i=!0,this.#s=new AbortController;const e=Oe(window.location.hash);e!==null&&this.#e.setActiveView(e),this.#a=this.#e.subscribe("activeView",t=>{this.#r(t)},{immediate:!0}),window.addEventListener("hashchange",()=>{const t=Oe(window.location.hash);t!==null&&t!==this.#e.get("activeView")&&this.#e.setActiveView(t)},{signal:this.#s.signal})}navigate(e){this.#e.setActiveView(e)}destroy(){this.#i=!1,this.#a?.(),this.#a=null,this.#s?.abort(),this.#s=null}#r(e){const t=R("section[data-view]",this.#t);for(const i of t){const n=i.dataset.view===e;i.classList.toggle("is-active",n),i.classList.toggle("is-hidden",!n),i.setAttribute("aria-hidden",n?"false":"true")}typeof document<"u"&&document.body!==null&&(document.body.dataset.activeView=e);const s=`#${e}`;if(window.location.hash!==s)try{window.history.replaceState(null,"",s)}catch{window.location.hash=s}}}function Ls(r=""){const e=new U,t=new _s(e,"dark"),s=new W(e),i=new us(e),a=new _e(r),n=new gs,l=new $s,c=new os,u=new ks(n),d=new AbortController,p=[];let h=!1;const b=new K(a,n,{onConnectionChange:T=>{T==="live"&&h?(h=!1,l.show(s.t("toast.streamReconnected"),"ok")):T==="offline"&&!h&&(h=!0,l.show(s.t("toast.streamFallbackPolling"),"warn"))}}),f=T=>(p.push(T),T),y=()=>{d.abort(),b.stop(),u.destroy(),c.clear(),l.clear();for(let T=p.length-1;T>=0;T-=1){const _=p[T];_!==void 0&&(typeof _=="function"?_():_.destroy())}p.length=0};return{storage:e,theme:t,i18n:s,layout:i,api:a,store:n,stream:b,toast:l,bus:c,router:u,signal:d.signal,use:f,dispose:y}}class Es{ctx;#e=!1;constructor(e=""){this.ctx=Ls(e)}start(){if(this.#e)return this;this.#e=!0;const e=()=>{this.#t(),this.ctx.router.start(),this.ctx.stream.start()};return document.readyState==="loading"?document.addEventListener("DOMContentLoaded",e,{once:!0,signal:this.ctx.signal}):e(),this}destroy(){this.#e=!1,this.ctx.dispose()}#t(){document.body!==null&&this.ctx.use(new st(document.body,this.ctx.i18n).mount());const e=m("#topbar");e!==null&&this.ctx.use(new vt(e,this.ctx).mount());const t=m("#sidebar");t!==null&&this.ctx.use(new z(t,this.ctx).mount());const s=m("#view-overview");s!==null&&this.ctx.use(new _t(s,this.ctx).mount());const i=m("#view-services");i!==null&&this.ctx.use(new Pt(i,this.ctx).mount());const a=m("#view-pipeline");a!==null&&this.ctx.use(new Mt(a,this.ctx).mount());const n=m("#view-terminal");n!==null&&this.ctx.use(new Jt(n,this.ctx).mount());const l=m("#view-traces");l!==null&&this.ctx.use(new es(l,this.ctx).mount());const c=m("#view-files");c!==null&&this.ctx.use(new pt(c,this.ctx).mount());const u=m("#view-settings");u!==null&&this.ctx.use(new Rt(u,this.ctx).mount());const d=m("#inspector-drawer"),p=m("#inspector-backdrop");d!==null&&this.ctx.use(new Bt(d,p,this.ctx).mount());const h=m("#statusbar");h!==null&&this.ctx.use(new ss(h,this.ctx.store,this.ctx.i18n).mount());const b=m("#toast-stack");b!==null&&this.ctx.use(new ns(b,this.ctx.toast).mount())}}const As=new Es().start();["localhost","127.0.0.1"].includes(window.location.hostname)&&(window.__facepayLogTerminal=As);
