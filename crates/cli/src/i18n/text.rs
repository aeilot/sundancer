// English => Simplified Chinese, Traditional Chinese, Japanese, Korean, Spanish.
text_catalog! {
    "Code" => ["编程", "編程", "コード", "코드", "Código"],
    "Messages to coding agents" => ["发给编程 Agent 的消息", "傳給編程 Agent 的訊息", "コーディングエージェントへのメッセージ", "코딩 에이전트에 보낸 메시지", "Mensajes a los agentes de código"],
    "Ask the master to coordinate one workspace. Shift+Tab leaves Code." => ["让 Master 协调一个工作区。按 Shift+Tab 离开编程模式。", "讓 Master 協調一個工作區。按 Shift+Tab 離開編程模式。", "マスターに一つのワークスペースを任せます。Shift+Tab でコードを終了。", "마스터가 작업 공간 하나를 조율합니다. Shift+Tab으로 코드 모드를 나갑니다.", "El maestro coordina un espacio de trabajo. Shift+Tab sale de Código."],
    "Coding workspace closed. Its agents keep working." => ["已退出编程工作区，其中的 Agent 会继续工作。", "已離開編程工作區，其中的 Agent 會繼續工作。", "ワークスペースを閉じました。エージェントは作業を続けます。", "작업 공간을 닫았습니다. 에이전트는 계속 작업합니다.", "Espacio cerrado. Sus agentes siguen trabajando."],
    "New coding workspace. Tell the master who should do what." => ["新的编程工作区。告诉 Master 每台设备做什么。", "新的編程工作區。告訴 Master 每部裝置做什麼。", "新しいワークスペースです。各端末の担当をマスターに伝えてください。", "새 작업 공간입니다. 각 장치가 할 일을 마스터에게 알려 주세요.", "Nuevo espacio de código. Indica al maestro qué hará cada equipo."],
    "Direct your coding agents" => ["给编程 Agent 分派或追加任务", "給編程 Agent 分派或追加任務", "コーディングエージェントに指示", "코딩 에이전트에 지시", "Dirige a tus agentes de código"],
    "Choose a coding workspace with /cow use first." => ["请先用 /cow use 选择编程工作区。", "請先用 /cow use 選擇編程工作區。", "先に /cow use でワークスペースを選んでください。", "먼저 /cow use로 작업 공간을 선택하세요.", "Elige antes un espacio con /cow use."],
    "Also sends each coding agent's task, messages, status and last reply." => ["还会发送各编程 Agent 的任务、消息、状态和最近回复。", "還會傳送各編程 Agent 的任務、訊息、狀態和最近回覆。", "各エージェントのタスク、メッセージ、状態、最新の返答も送信します。", "각 코딩 에이전트의 작업, 메시지, 상태 및 마지막 답변도 보냅니다.", "También envía la tarea, los mensajes, el estado y la última respuesta de cada agente."],
    "Messages to agents you already approved are delivered at once. New work, tests and write-back open a review." => ["发给已批准 Agent 的消息会立即送达。新任务、复测和写回仍需审阅。", "傳給已核准 Agent 的訊息會立即送達。新任務、複測和寫回仍需審閱。", "承認済みエージェントへのメッセージは即時送信します。新規作業、再テスト、書き戻しは確認します。", "승인된 에이전트에는 메시지를 바로 보냅니다. 새 작업, 재테스트 및 적용은 검토합니다.", "Los mensajes a agentes aprobados se entregan al momento. El trabajo nuevo, las pruebas y la escritura requieren revisión."],
    "Next messages in this scope send on Enter. O sends text once." => ["此范围内的后续消息按 Enter 直接发送。O 仅发送本次。", "此範圍內的後續訊息按 Enter 直接傳送。O 僅傳送本次。", "この範囲の次のメッセージは Enter で送信。O は今回のみ。", "이 범위의 다음 메시지는 Enter로 전송됩니다. O는 이번만 보냅니다.", "Los siguientes mensajes se envían con Enter. O envía solo este."],
    "S Grant + run   Y Grant   Esc" => ["S 授权并运行   Y 仅授权   Esc","S 授權並執行   Y 僅授權   Esc","S 許可して実行   Y 許可   Esc","S 승인 후 실행   Y 승인   Esc","S Aprobar y ejecutar   Y Aprobar   Esc"],
    "S grants and starts this local plan now. Y grants access only." => [
        "按 S 授权并立即启动此本机计划。按 Y 仅授权。",
        "按 S 授權並立即啟動這個本機計畫。按 Y 僅授權。",
        "S でこのローカル計画を許可して実行します。Y は許可のみです。",
        "S는 이 로컬 계획을 승인하고 바로 실행합니다. Y는 승인만 합니다.",
        "S autoriza e inicia este plan local. Y solo concede acceso."
    ],
    "L With stderr   Y Without   Esc" => ["L 含错误日志   Y 不含   Esc","L 含錯誤記錄   Y 不含   Esc","L エラー付き   Y なし   Esc","L 오류 포함   Y 제외   Esc","L Con stderr   Y Sin él   Esc"],
    "L shares the following local stderr excerpt once. Check for secrets. Y excludes it." => ["L 仅本次发送以下本机错误日志。请检查有无敏感信息。Y 不发送日志。","L 僅這次傳送以下本機錯誤記錄。請檢查是否有敏感資訊。Y 不傳送記錄。","L で次のエラーを今回のみ共有。機密情報に注意。Y で共有しません。","L로 이번에만 로컬 오류를 공유합니다. 민감한 정보를 확인하세요. Y는 제외합니다.","L comparte este extracto local una vez. Revisa si hay secretos. Y lo omite."],
    "Attach verified results or shared text once" => ["单次附加已验证结果或共享文本","單次附上已驗證結果或共享文字","検証済みの結果や共有テキストを一度添付","검증된 결과 또는 공유 텍스트를 한 번 첨부","Adjuntar resultados o texto compartido una vez"],
    "R Send + results   Y Text   Esc" => ["R 带结果发送   Y 不带结果   Esc","R 附上結果   Y 不附結果   Esc","R 結果付き   Y 結果なし   Esc","R 결과 포함   Y 결과 제외   Esc","R Con archivos  Y Sin ellos  Esc"],
    "Y Send with files once   Esc" => ["Y 发送附件一次   Esc 取消","Y 傳送附件一次   Esc 取消","Y 添付して一度送信   Esc","Y 파일과 함께 한 번 전송   Esc","Y Enviar archivos una vez   Esc"],
    "R includes these verified files once. Y omits them." => ["按 R 仅本次附带以下已验证文件，按 Y 不附带。","按 R 僅這次附上以下已驗證檔案，按 Y 不附上。","R で今回のみ検証済みファイルを添付。Y で添付なし。","R로 이번에만 검증된 파일을 첨부합니다. Y는 제외합니다.","R incluye estos archivos verificados una vez. Y los omite."],
    "Send these files to the provider once" => ["仅本次向模型服务发送以下文件","僅這次向模型服務傳送以下檔案","今回のみプロバイダーに送信するファイル","이번에만 공급자에게 보낼 파일","Enviar estos archivos al proveedor una vez"],
    "Review scripts and CI on a trusted worker" => ["跨设备审核脚本与 CI", "跨裝置審核腳本與 CI", "他の端末のスクリプトと CI を確認", "다른 장치의 스크립트 및 CI 검토", "Revisar scripts y CI en otro equipo"],
    "Delegate approvals?" => ["委托审批权限？", "委託審批權限？", "承認を委任しますか？", "승인을 위임할까요?", "¿Delegar aprobaciones?"],
    "Revoke this delegation?" => ["撤销这项委托？", "撤銷這項委託？", "この委任を取り消しますか？", "이 위임을 취소할까요?", "¿Revocar esta delegación?"],
    "Start automatic review?" => ["启动自动审批？", "啟動自動審批？", "自動審査を開始しますか？", "자동 검토를 시작할까요?", "¿Iniciar revisión automática?"],
    "Approve this request?" => ["批准这项请求？", "核准這項請求？", "この要求を承認しますか？", "이 요청을 승인할까요?", "¿Aprobar esta solicitud?"],
    "Decline this request?" => ["拒绝这项请求？", "拒絕這項請求？", "この要求を拒否しますか？", "이 요청을 거절할까요?", "¿Rechazar esta solicitud?"],
    "The reviewer can read source and grant native execution. A controller can approve its own requests if selected." => ["审核设备可查看源码并授权原生执行。若选择提交设备，它可批准自己的请求。", "審核裝置可讀取原始碼並授權原生執行。選擇提交裝置將允許其自行核准。", "審査端末はソースを読み、ネイティブ実行を許可できます。送信端末を選ぶと自己承認が可能です。", "검토 장치가 소스를 읽고 실행을 허용할 수 있습니다. 제출 장치를 선택하면 자체 승인도 가능합니다.", "El revisor puede leer código y autorizar la ejecución nativa. Si eliges al solicitante, podrá aprobar sus propias solicitudes."],
    "Send source to this model and automatically approve positive decisions. This can use paid quota." => ["将源码发送给此模型，自动批准审核通过的请求。可能消耗付费额度。", "將原始碼傳給此模型並自動核准通過的請求。可能使用付費額度。", "ソースをモデルに送り、審査を通った要求を自動承認します。料金が発生する場合があります。", "모델에 소스를 보내고 통과한 요청을 자동 승인합니다. 유료 할당량을 사용할 수 있습니다.", "Se enviará el código al modelo y se aprobarán las solicitudes aceptadas. Puede consumir cuota de pago."],
    "uv can download packages on this worker." => [
        "uv 可以在此设备上下载依赖包。","uv 可以在這台裝置上下載相依套件。","uv はこの端末でパッケージをダウンロードできます。","이 장치에서 uv가 패키지를 다운로드할 수 있습니다.","uv puede descargar paquetes en este equipo."
    ],
    "Sign-in failed. Check claude auth status and sign in with claude auth login." => [
        "认证失败。用 claude auth status 检查登录，必要时运行 claude auth login。",
        "驗證失敗。用 claude auth status 檢查登入，必要時執行 claude auth login。",
        "認証失敗。claude auth status で確認し、必要なら claude auth login を実行。",
        "인증 실패. claude auth status 확인 후 필요하면 claude auth login 실행.",
        "Autenticación fallida. Comprueba claude auth status e inicia sesión con claude auth login."
    ],
    "Sign-in failed. Check codex login status." => [
        "认证失败。运行 codex login status 检查登录。",
        "驗證失敗。執行 codex login status 檢查登入。",
        "認証失敗。codex login status で確認。",
        "인증 실패. codex login status를 확인하세요.",
        "Autenticación fallida. Comprueba codex login status."
    ],
    "Sign-in failed. Check the provider on its device." => [
        "认证失败。请在运行 Agent 的设备上检查登录。",
        "驗證失敗。請在執行 Agent 的裝置上檢查登入。",
        "認証失敗。実行端末のログインを確認してください。",
        "인증 실패. 실행 기기에서 로그인을 확인하세요.",
        "Autenticación fallida. Comprueba la sesión en el dispositivo."
    ],
    "Quota exhausted. Check /usage before retrying." => [
        "额度已用完。重试前先看 /usage。",
        "額度已用完。重試前先看 /usage。",
        "上限に達しました。再試行前に /usage を確認。",
        "할당량 소진. 재시도 전에 /usage를 확인하세요.",
        "Cuota agotada. Revisa /usage antes de reintentar."
    ],
    "Request timed out. Check /usage before retrying." => [
        "请求超时。重试前先看 /usage。",
        "請求逾時。重試前先看 /usage。",
        "タイムアウト。再試行前に /usage を確認。",
        "요청 시간 초과. 재시도 전에 /usage를 확인하세요.",
        "Tiempo agotado. Revisa /usage antes de reintentar."
    ],
    "Cannot start the agent. Check /setup and the executable path." => [
        "无法启动 Agent。请检查 /setup 和可执行文件路径。",
        "無法啟動 Agent。請檢查 /setup 和執行檔路徑。",
        "起動できません。/setup と実行ファイルのパスを確認。",
        "시작할 수 없습니다. /setup 및 실행 파일 경로를 확인하세요.",
        "No se pudo iniciar el agente. Comprueba /setup y la ruta del ejecutable."
    ],
    "Invalid structured reply. Check /model and the CLI version." => [
        "回复格式无效。请检查 /model 和 CLI 版本。",
        "回覆格式無效。請檢查 /model 和 CLI 版本。",
        "応答形式が無効です。/model と CLI のバージョンを確認。",
        "응답 형식 오류. /model 및 CLI 버전을 확인하세요.",
        "Formato de respuesta inválido. Revisa /model y la versión de la CLI."
    ],
    "Model or effort rejected. Check /model and /effort." => [
        "模型或思考强度被拒绝。请检查 /model 和 /effort。",
        "模型或思考強度被拒絕。請檢查 /model 和 /effort。",
        "モデルまたは推論強度が拒否されました。/model と /effort を確認。",
        "모델 또는 추론 강도가 거부되었습니다. /model 및 /effort를 확인하세요.",
        "Modelo o esfuerzo rechazado. Revisa /model y /effort."
    ],
    "No usable reply. Check agent sign-in, /model and /usage." => [
        "没有可用回复。请检查 Agent 登录、/model 和 /usage。",
        "沒有可用回覆。請檢查 Agent 登入、/model 和 /usage。",
        "応答を取得できません。ログイン、/model と /usage を確認。",
        "사용 가능한 응답이 없습니다. 로그인, /model 및 /usage를 확인하세요.",
        "Sin respuesta válida. Revisa la sesión, /model y /usage."
    ],
    "Reasoning effort" => [
        "思考强度", "思考強度", "推論の強度", "추론 강도", "Esfuerzo de razonamiento"
    ],
    "Reasoning summary" => [
        "推理摘要", "推理摘要", "推論の要約", "추론 요약", "Resumen de razonamiento"
    ],
    "Thinking" => [
        "思考中", "思考中", "思考中", "생각 중", "Razonando"
    ],
    "New conversation" => [
        "新对话", "新對話", "新しい会話", "새 대화", "Nueva conversación"
    ],
    "Keep tasks and history" => [
        "保留任务与历史记录", "保留任務與歷史記錄", "タスクと履歴を保持", "작업 및 기록 유지", "Conservar tareas e historial"
    ],
    "needs review" => [
        "需要审阅",
        "需要審閱",
        "要確認",
        "검토 필요",
        "requiere revisión"
    ],
    "agent review required" => [
        "需确认 Agent 调用",
        "需確認 Agent 呼叫",
        "エージェント呼び出しの確認が必要",
        "에이전트 호출 검토 필요",
        "revisar llamadas al agente"
    ],
    "interrupted" => [
        "已中断",
        "已中斷",
        "中断",
        "중단됨",
        "interrumpido"
    ],
    "retry limit" => [
        "已达重试上限",
        "已達重試上限",
        "再試行の上限",
        "재시도 한도 도달",
        "límite de reintentos"
    ],
    "waiting to retry" => [
        "等待重试",
        "等待重試",
        "再試行を待機中",
        "재시도 대기 중",
        "esperando para reintentar"
    ],
    "identity or path changed" => [
        "设备身份或路径已变更",
        "裝置身分或路徑已變更",
        "デバイスの識別情報またはパスが変更されました",
        "기기 식별 정보 또는 경로 변경",
        "identidad o ruta modificada"
    ],
    "restarted" => [
        "已重启",
        "已重新啟動",
        "再起動済み",
        "다시 시작됨",
        "reiniciado"
    ],
    "not installed" => [
        "未安装",
        "未安裝",
        "未インストール",
        "설치되지 않음",
        "sin instalar"
    ],
    "installed" => [
        "已安装",
        "已安裝",
        "インストール済み",
        "설치됨",
        "instalado"
    ],
    "unmanaged" => [
        "非本工作区管理",
        "非此工作區管理",
        "管理対象外",
        "관리 대상 아님",
        "gestión externa"
    ],
    "planned" => [
        "已计划",
        "已規劃",
        "計画済み",
        "계획됨",
        "planificado"
    ],
    "idle" => [
        "空闲",
        "閒置",
        "待機",
        "대기",
        "inactivo"
    ],
    "review" => [
        "审阅",
        "審閱",
        "確認",
        "검토",
        "revisión"
    ],
    "preview" => [
        "预览",
        "預覽",
        "プレビュー",
        "미리 보기",
        "vista previa"
    ],
    "invalid" => [
        "无效",
        "無效",
        "無効",
        "유효하지 않음",
        "no válido"
    ],
    "authorize" => [
        "申请授权",
        "申請授權",
        "承認の依頼",
        "권한 요청",
        "solicitar autorización"
    ],
    "renew" => [
        "重新授权",
        "重新授權",
        "再承認",
        "재승인",
        "renovar"
    ],
    "rerun" => [
        "再次运行",
        "再次執行",
        "再実行",
        "다시 실행",
        "volver a ejecutar"
    ],
    "update available" => [
        "有新版本",
        "有新版本",
        "更新あり",
        "업데이트 가능",
        "actualización disponible"
    ],
    "ahead of stable" => [
        "高于稳定版",
        "高於穩定版",
        "安定版より新しいバージョン",
        "안정 버전보다 최신",
        "posterior a la estable"
    ],
    "Choose one master or use /team to assign parallel questions." => [
        "请选择一个主 Agent，或用 /team 分配并行任务。",
        "請選擇一個主 Agent，或用 /team 分配平行任務。",
        "メインを1つ選ぶか、/team で複数の質問を割り当てます。",
        "대표 에이전트를 하나 선택하거나 /team 으로 병렬 질문을 할당하세요.",
        "Elige un agente principal o usa /team para repartir preguntas en paralelo."
    ],
    "No tracked controllers." => [
        "暂无跟踪中的控制器。",
        "目前未追蹤控制器。",
        "追跡中のコントローラーはありません。",
        "추적 중인 컨트롤러가 없습니다.",
        "No hay controladores en seguimiento."
    ],
    "Review worker decisions before /ci resume." => [
        "请先核对各设备的审批状态，再用 /ci resume 继续。",
        "請先確認各裝置的審核狀態，再用 /ci resume 繼續。",
        "各ワーカーの承認状況を確認し、/ci resume で再開します。",
        "작업 노드의 승인 상태를 확인한 후 /ci resume 으로 계속하세요.",
        "Revisa las decisiones de los nodos antes de usar /ci resume."
    ],
    "One planning call. Review parallel questions and local synthesis with /plan. Workers use their configured models. No workspace reads." => [
        "调用一次主 Agent 规划。用 /plan 查看并行分工和本机汇总。执行端使用各自配置的模型，不读取工作目录。",
        "呼叫一次主 Agent 規劃。用 /plan 檢視並行分工和本機彙整。執行端使用各自設定的模型，不讀取工作目錄。",
        "計画の呼び出しは1回です。/plan で並列の質問とローカルでの統合を確認します。各ワーカーは設定済みのモデルを使い、作業ディレクトリは読みません。",
        "계획에 한 번 호출합니다. /plan 에서 병렬 질문과 로컬 종합을 검토하세요. 작업 노드는 설정된 모델을 사용하며 작업 디렉터리를 읽지 않습니다.",
        "Una consulta para planificar. Revisa las preguntas paralelas y la síntesis local con /plan. Cada nodo usa su modelo configurado. Sin acceso al proyecto."
    ],
    "Split a goal between analysts and synthesize their answers" => [
        "分配分析任务并汇总各方回答",
        "分配分析任務並彙整各方回答",
        "複数のエージェントに分析を分担し回答を統合",
        "분석 작업을 나누고 답변 종합",
        "Repartir el análisis y sintetizar las respuestas"
    ],
    "Team conclusion" => [
        "团队结论",
        "團隊結論",
        "チームの結論",
        "팀 결론",
        "Conclusión del equipo"
    ],
    "Dashboard" => [
        "总览",
        "總覽",
        "ダッシュボード",
        "대시보드",
        "Panel"
    ],
    "Devices" => [
        "设备",
        "裝置",
        "デバイス",
        "기기",
        "Dispositivos"
    ],
    "Approvals" => [
        "审批",
        "審核",
        "承認",
        "승인",
        "Aprobaciones"
    ],
    "System" => [
        "系统",
        "系統",
        "システム",
        "시스템",
        "Sistema"
    ],
    "Login service" => [
        "登录服务",
        "登入服務",
        "ログインサービス",
        "로그인 서비스",
        "Servicio al iniciar sesión"
    ],
    "Devices, tasks and approvals" => [
        "设备、任务与审批",
        "裝置、工作與審核",
        "デバイス、タスク、承認",
        "기기, 작업 및 승인",
        "Dispositivos, tareas y aprobaciones"
    ],
    "←→ Tabs   ↑↓ Select   Enter Open   R Refresh   Esc Back" => [
        "←→ 分页   ↑↓ 选择   Enter 打开   R 刷新   Esc 返回",
        "←→ 分頁   ↑↓ 選擇   Enter 開啟   R 重新整理   Esc 返回",
        "←→ タブ   ↑↓ 選択   Enter 開く   R 更新   Esc 戻る",
        "←→ 탭   ↑↓ 선택   Enter 열기   R 새로 고침   Esc 뒤로",
        "←→ Pestañas   ↑↓ Elegir   Enter Abrir   R Actualizar   Esc Volver"
    ],
    "←→ Tabs   ↑↓ Select   Enter   Esc" => [
        "←→ 分页   ↑↓ 选择   Enter   Esc",
        "←→ 分頁   ↑↓ 選擇   Enter   Esc",
        "←→ タブ   ↑↓ 選択   Enter   Esc",
        "←→ 탭   ↑↓ 선택   Enter   Esc",
        "←→ Panel   ↑↓ Elegir   Enter   Esc"
    ],
    "No pending approvals." => [
        "没有待审批的请求。",
        "沒有待審核的請求。",
        "保留中の承認はありません。",
        "대기 중인 승인 요청이 없습니다.",
        "No hay aprobaciones pendientes."
    ],
    "Refresh failed. Showing the last observation." => [
        "刷新失败，显示上次状态。",
        "重新整理失敗，顯示上次狀態。",
        "更新失敗。前回の状態を表示しています。",
        "새로 고침 실패. 마지막 상태를 표시합니다.",
        "Falló la actualización. Se muestra la última lectura."
    ],
    "Open the default worker at login. Existing custom workers stay under manual control." => [
        "登录时启动默认工作端。自定义工作端仍由你管理。",
        "登入時啟動預設工作端。自訂工作端仍由你管理。",
        "ログイン時に標準ワーカーを起動します。既存のカスタムワーカーは手動管理のままです。",
        "로그인 시 기본 워커를 시작합니다. 사용자 지정 워커는 수동으로 관리합니다.",
        "Inicia el trabajador predeterminado al acceder. Los personalizados siguen bajo control manual."
    ],
    "Project workspace" => [
        "项目工作区",
        "專案工作區",
        "プロジェクト作業領域",
        "프로젝트 작업 공간",
        "Espacio del proyecto"
    ],
    "Remember this project" => [
        "记住此项目",
        "記住此專案",
        "プロジェクトを記憶",
        "이 프로젝트 기억",
        "Recordar este proyecto"
    ],
    "Project CI" => [
        "项目 CI",
        "專案 CI",
        "プロジェクト CI",
        "프로젝트 CI",
        "CI del proyecto"
    ],
    "Review project CI" => [
        "审阅项目 CI",
        "審核專案 CI",
        "プロジェクト CI を確認",
        "프로젝트 CI 검토",
        "Revisar CI del proyecto"
    ],
    "Edit private copies and review changes" => [
        "在独立副本中编辑并审核改动",
        "在獨立副本中編輯並審核變更",
        "専用コピーで編集して変更を確認",
        "개별 복사본 편집 및 변경 사항 검토",
        "Editar copias privadas y revisar los cambios"
    ],
    "Checking workspace changes…" => [
        "正在检查工作区改动…",
        "正在檢查工作區變更…",
        "ワークスペースの変更を確認中…",
        "작업 공간 변경 사항 확인 중…",
        "Revisando los cambios del espacio de trabajo…"
    ],
    "Apply this tested diff to the original worktree?" => [
        "将已通过测试的改动写回原工作目录？",
        "將已通過測試的變更寫回原工作目錄？",
        "テスト済みの変更を元の作業ツリーに適用しますか？",
        "테스트를 통과한 변경 사항을 원래 작업 트리에 적용할까요?",
        "¿Aplicar los cambios probados al árbol de trabajo original?"
    ],
    "Share these inputs and request one run per worker?" => [
        "共享这些输入并在每台设备上申请运行一次？",
        "共享這些輸入並在每台裝置上申請執行一次？",
        "これらの入力を共有し、各ワーカーに1回ずつ実行を依頼しますか？",
        "이 입력을 공유하고 각 작업자에게 한 번씩 실행을 요청할까요?",
        "¿Compartir estas entradas y solicitar una ejecución por dispositivo?"
    ],
    "Reading the pinned CI request…" => [
        "正在读取已固定的 CI 请求…",
        "正在讀取已固定的 CI 請求…",
        "固定した CI 依頼を読み込み中…",
        "고정된 CI 요청 읽는 중…",
        "Leyendo la solicitud de CI fijada…"
    ],
    "Share the listed files, approve local tests and request one run?" => [
        "共享所列文件、批准本机测试并请求一次运行？",
        "分享所列檔案、核准本機測試並請求執行一次？",
        "表示したファイルを共有し、ローカルテストを許可して 1 回実行しますか？",
        "표시된 파일을 공유하고 로컬 테스트를 승인한 뒤 한 번 실행할까요?",
        "¿Compartir los archivos, aprobar pruebas locales y solicitar una ejecución?"
    ],
    "Continue this saved CI request with its original files?" => [
        "使用原始文件继续这份已保存的 CI 请求？",
        "使用原始檔案繼續這項已儲存的 CI 請求？",
        "保存された CI 依頼を元のファイルで続行しますか？",
        "원본 파일로 저장된 CI 요청을 계속할까요?",
        "¿Continuar esta solicitud de CI con los archivos originales?"
    ],
    "Allow these CI tests on this device?" => [
        "允许在这台设备上运行这些 CI 测试？",
        "允許在這部裝置上執行這些 CI 測試？",
        "このデバイスでこの CI テストを許可しますか？",
        "이 기기에서 이 CI 테스트를 허용할까요?",
        "¿Permitir estas pruebas de CI en este dispositivo?"
    ],
    "Decline this CI request?" => [
        "拒绝这份 CI 请求？",
        "拒絕這項 CI 請求？",
        "この CI 依頼を拒否しますか？",
        "이 CI 요청을 거절할까요?",
        "¿Rechazar esta solicitud de CI?"
    ],
    "CI status and verified results" => [
        "CI 状态和已核验结果",
        "CI 狀態與已驗證結果",
        "CI 状態と検証済み結果",
        "CI 상태 및 검증된 결과",
        "Estado y resultados verificados de CI"
    ],
    "Incoming CI requests" => [
        "收到的 CI 请求",
        "收到的 CI 請求",
        "受信した CI 依頼",
        "수신한 CI 요청",
        "Solicitudes de CI recibidas"
    ],
    "Targets" => [
        "目标设备",
        "目標裝置",
        "対象デバイス",
        "대상 기기",
        "Destinos"
    ],
    "Use sundancer init in this directory to set up CI." => [
        "在该目录运行 sundancer init 配置 CI。",
        "在此目錄執行 sundancer init 設定 CI。",
        "このディレクトリで sundancer init を実行して CI を設定してください。",
        "이 디렉터리에서 sundancer init 을 실행해 CI를 설정하세요.",
        "Ejecuta sundancer init en este directorio para configurar CI."
    ],
    "Controller recovery" => [
        "控制器恢复",
        "控制器復原",
        "コントローラーの復旧",
        "컨트롤러 복구",
        "Recuperación del controlador"
    ],
    "Desktop notifications" => [
        "桌面通知",
        "桌面通知",
        "デスクトップ通知",
        "데스크톱 알림",
        "Notificaciones de escritorio"
    ],
    "Check for updates" => [
        "检查更新",
        "檢查更新",
        "更新を確認",
        "업데이트 확인",
        "Buscar actualizaciones"
    ],
    "Enabled" => [
        "已开启",
        "已啟用",
        "有効",
        "사용",
        "Activado"
    ],
    "Disabled" => [
        "已关闭",
        "已停用",
        "無効",
        "사용 안 함",
        "Desactivado"
    ],
    "Reading settings…" => [
        "正在读取设置…",
        "正在讀取設定…",
        "設定を読み込み中…",
        "설정 읽는 중…",
        "Leyendo ajustes…"
    ],
    "Checking GitHub releases…" => [
        "正在检查 GitHub 发布版本…",
        "正在檢查 GitHub 發行版本…",
        "GitHub リリースを確認中…",
        "GitHub 릴리스 확인 중…",
        "Consultando versiones de GitHub…"
    ],
    "Resume interrupted script controllers. Paused runs and model calls need your review." => [
        "自动恢复意外中断的脚本控制器。暂停的任务和模型调用需要你确认。",
        "自動復原意外中斷的指令碼控制器。暫停的工作和模型呼叫需經確認。",
        "中断されたスクリプトの制御を復旧します。一時停止中の実行とモデル呼び出しは確認が必要です。",
        "중단된 스크립트 컨트롤러를 복구합니다. 일시 정지된 실행과 모델 호출은 확인이 필요합니다.",
        "Recupera los controladores de scripts interrumpidos. Revisa las pausas y las llamadas al modelo."
    ],
    "Only generic approval and result notices appear on your desktop." => [
        "桌面仅显示通用审批和结果提醒。",
        "桌面僅顯示一般審核與結果通知。",
        "デスクトップには承認や結果の通知のみ表示します。",
        "데스크톱에는 일반 승인 및 결과 알림만 표시합니다.",
        "El escritorio solo mostrará avisos generales de aprobación y resultados."
    ],
    "Notification delivery failed. Check desktop permissions." => [
        "通知发送失败，请检查桌面权限。",
        "通知傳送失敗，請檢查桌面權限。",
        "通知を送信できません。権限を確認してください。",
        "알림을 전송할 수 없습니다. 권한을 확인하세요.",
        "No se pudo enviar el aviso. Revisa los permisos."
    ],
    "Background check failed. See /recovery and /notifications." => [
        "后台检查失败，请查看 /recovery 和 /notifications。",
        "背景檢查失敗，請查看 /recovery 和 /notifications。",
        "バックグラウンド確認失敗。/recovery と /notifications を参照。",
        "백그라운드 확인 실패. /recovery 및 /notifications 를 확인하세요.",
        "Error de comprobación en segundo plano. Consulta /recovery y /notifications."
    ],
    "Finish active tasks and stop services before upgrading." => [
        "升级前请先完成任务并停止服务。",
        "升級前請先完成工作並停止服務。",
        "更新前にタスクを完了してサービスを停止してください。",
        "업그레이드 전 작업을 완료하고 서비스를 중지하세요.",
        "Termina las tareas y detén los servicios antes de actualizar."
    ],
    "Local storage and retention" => [
        "本地存储与保留策略",
        "本機儲存與保留原則",
        "ローカルストレージと保持期間",
        "로컬 저장소와 보존 기간",
        "Almacenamiento local y retención"
    ],
    "Automatic retention off" => [
        "自动清理已关闭",
        "自動清理已停用",
        "自動削除はオフ",
        "자동 정리 꺼짐",
        "Limpieza automática desactivada"
    ],
    "Mission   ·   Work copies   ·   Indexed outputs   ·   Eligible" => [
        "项目   ·   工作副本   ·   已登记产物   ·   可清理",
        "專案   ·   工作副本   ·   已登記產物   ·   可清理",
        "ミッション   ·   作業コピー   ·   登録済み出力   ·   削除可",
        "미션   ·   작업 사본   ·   등록된 출력   ·   삭제 가능",
        "Misión   ·   Copias   ·   Salidas registradas   ·   Se puede borrar"
    ],
    "Preview only. Outputs, snapshots, receipts and grant records stay in place." => [
        "仅预览。保留产物、快照、回执和授权记录。",
        "僅預覽。保留產物、快照、收據和授權記錄。",
        "プレビューのみ。出力、スナップショット、受領記録、許可履歴を保持します。",
        "미리보기입니다. 출력, 스냅샷, 영수증 및 권한 기록은 유지됩니다.",
        "Solo vista previa. Se conservan salidas, instantáneas, recibos y permisos."
    ],
    "This grant requires file inputs. Use /pipeline start FILE." => [
        "此授权需要输入文件。请使用 /pipeline start FILE。",
        "此授權需要輸入檔案。請使用 /pipeline start FILE。",
        "この許可には入力ファイルが必要です。/pipeline start FILE を使ってください。",
        "이 권한에는 입력 파일이 필요합니다. /pipeline start FILE 명령을 사용하세요.",
        "Este permiso requiere archivos de entrada. Usa /pipeline start FILE."
    ],
    // Command arguments
    "Run every combination on each device" => [
        "每台设备运行所有组合",
        "每台裝置執行所有組合",
        "各デバイスですべての組み合わせを実行",
        "각 기기에서 모든 조합 실행",
        "Ejecutar todas las combinaciones en cada dispositivo"
    ],
    "Wait for all workers before disconnecting" => [
        "断开前等待所有节点确认",
        "中斷連線前等待所有節點確認",
        "切断前に全ワーカーの確認を待機",
        "연결 종료 전 모든 워커의 응답 대기",
        "Esperar a todos los nodos antes de desconectar"
    ],
    "History unavailable · /sent" => [
        "暂时无法读取记录 · /sent",
        "暫時無法讀取記錄 · /sent",
        "履歴を取得できません · /sent",
        "기록을 읽을 수 없음 · /sent",
        "Historial no disponible · /sent"
    ],
    "No deliveries · /send or /design" => [
        "暂无已发送请求 · /send 或 /design",
        "尚無已送出的請求 · /send 或 /design",
        "未送信 · /send または /design",
        "보낸 요청 없음 · /send 또는 /design",
        "Sin envíos · /send o /design"
    ],
    "This session only" => [
        "仅本次会话",
        "僅此工作階段",
        "このセッションのみ",
        "이 세션에서만",
        "Solo esta sesión"
    ],
    "Always trust this directory" => [
        "始终信任此目录",
        "一律信任此目錄",
        "常にこのディレクトリを信頼",
        "이 디렉터리를 항상 신뢰",
        "Confiar siempre en este directorio"
    ],
    "Trusted running container" => [
        "正在运行的可信容器",
        "執行中的可信容器",
        "実行中の信頼済みコンテナ",
        "실행 중인 신뢰할 수 있는 컨테이너",
        "Contenedor en ejecución de confianza"
    ],
    "Stop tracking without cancelling work" => [
        "停止跟踪，任务继续运行",
        "停止追蹤，工作繼續執行",
        "作業を中止せずに追跡を停止",
        "작업을 취소하지 않고 추적 중지",
        "Dejar de seguir sin cancelar el trabajo"
    ],
    "↑↓ Select   Tab Complete   Enter Submit   Esc Hide" => [
        "↑↓ 选择   Tab 补全   Enter 提交   Esc 收起",
        "↑↓ 選擇   Tab 補全   Enter 送出   Esc 收合",
        "↑↓ 選択   Tab 補完   Enter 送信   Esc 非表示",
        "↑↓ 선택   Tab 자동 완성   Enter 제출   Esc 숨기기",
        "↑↓ Elegir   Tab Completar   Enter Enviar   Esc Ocultar"
    ],
    "↑↓ Select   Tab Complete   Esc Hide" => [
        "↑↓ 选择   Tab 补全   Esc 收起",
        "↑↓ 選擇   Tab 補全   Esc 收合",
        "↑↓ 選択   Tab 補完   Esc 非表示",
        "↑↓ 선택   Tab 완성   Esc 숨기기",
        "↑↓ Elegir   Tab Completar   Esc Ocultar"
    ],
    "Enter/Tab Complete   Esc Hide" => [
        "Enter/Tab 补全   Esc 收起",
        "Enter/Tab 補全   Esc 收合",
        "Enter/Tab 補完   Esc 非表示",
        "Enter/Tab 완성   Esc 숨기기",
        "Enter/Tab Completar   Esc Ocultar"
    ],
    // containers
    "Experimental BoxLite microVM. Fresh Linux guest, offline, 1 vCPU, 256 MiB. Trust the local OCI image." => [
        "实验性 BoxLite 微虚拟机。全新离线 Linux，1 vCPU，256 MiB。请仅使用可信 OCI 镜像。",
        "實驗性 BoxLite 微虛擬機。全新離線 Linux，1 vCPU，256 MiB。請僅使用可信 OCI 映像檔。",
        "実験的な BoxLite microVM。毎回新しいオフライン Linux 環境、1 vCPU、256 MiB。信頼できるローカル OCI イメージを使ってください。",
        "실험용 BoxLite microVM. 매번 새 오프라인 Linux 환경을 사용합니다. 1 vCPU, 256 MiB. 신뢰하는 로컬 OCI 이미지를 사용하세요.",
        "MicroVM experimental de BoxLite. Linux nuevo sin red, 1 vCPU y 256 MiB. Usa una imagen OCI local de confianza."
    ],
    "Native process with your file and network permissions. No OS sandbox." => [
        "原生进程将使用你的文件和网络权限。无操作系统沙箱。",
        "原生程式將使用你的檔案和網路權限。無作業系統沙箱。",
        "あなたのファイルとネットワークの権限で動作します。OS のサンドボックスはありません。",
        "사용자의 파일 및 네트워크 권한으로 실행합니다. OS 샌드박스가 없습니다.",
        "Proceso nativo con tus permisos de archivos y red. Sin aislamiento del sistema operativo."
    ],
    "Docker image. Fresh container per attempt, offline, no host mounts, UID 65534." => [
        "Docker 镜像。每次尝试新建离线容器，无主机挂载，UID 65534。",
        "Docker 映像檔。每次嘗試新建離線容器，無主機掛載，UID 65534。",
        "Docker イメージ。試行ごとにコンテナを新規作成。ネットワークとホストのマウントなし、UID 65534。",
        "Docker 이미지. 시도마다 새 컨테이너를 사용합니다. 네트워크와 호스트 마운트 없음, UID 65534.",
        "Imagen de Docker. Cada intento usa un contenedor nuevo sin red ni montajes del host, con UID 65534."
    ],
    "Running container. Shares its files, mounts, processes and network. Only use a trusted container." => [
        "运行中容器。共享其文件、挂载、进程与网络。请仅使用可信容器。",
        "執行中容器。共享其檔案、掛載、程式與網路。請僅使用可信容器。",
        "実行中のコンテナとファイル、マウント、プロセス、ネットワークを共有します。信頼できるコンテナのみを使ってください。",
        "실행 중인 컨테이너와 파일, 마운트, 프로세스, 네트워크를 공유합니다. 신뢰하는 컨테이너만 사용하세요.",
        "Comparte archivos, montajes, procesos y red con el contenedor en ejecución. Usa solo contenedores de confianza."
    ],

    // fleet
    "use @all by itself" => [
        "请单独使用 @all",
        "請單獨使用 @all",
        "@all は他のデバイス名と併用できません",
        "@all과 다른 기기를 함께 지정할 수 없습니다",
        "Usa @all sin otros dispositivos"
    ],
    "choose devices with @name" => [
        "用 @name 选择设备",
        "用 @name 選擇裝置",
        "@名前 でデバイスを選んでください",
        "@이름으로 기기를 선택하세요",
        "Elige dispositivos con @nombre"
    ],
    "duplicate device" => [
        "设备重复",
        "裝置重復",
        "デバイスが重複しています",
        "중복된 기기입니다",
        "Dispositivo duplicado"
    ],
    "use /name @device arch" => [
        "用法 /name @device arch",
        "用法 /name @device arch",
        "/name @device arch を使ってください",
        "/name @device arch 형식을 사용하세요",
        "Usa /name @device arch"
    ],
    "choose a unique short name" => [
        "请选择不重复的短名称",
        "請選擇不重復的短名稱",
        "重複しない短い名前を選んでください",
        "중복되지 않는 짧은 이름을 선택하세요",
        "Elige un nombre corto y único"
    ],

    // managed
    "Skill destination must be a regular directory" => [
        "Skill 目标必须是普通目录",
        "Skill 目標必須是普通目錄",
        "Skill の保存先には通常のディレクトリを指定してください",
        "Skill 대상은 일반 디렉터리여야 합니다",
        "El destino de la Skill debe ser un directorio normal"
    ],
    "invalid Skill directory" => [
        "Skill 目录无效",
        "Skill 目錄無效",
        "Skill のディレクトリが無効です",
        "올바르지 않은 Skill 디렉터리입니다",
        "Directorio de Skill no válido"
    ],
    "Managed MCP path or access changed. Review removal before reconnecting." => [
        "托管 MCP 的路径或权限已更改。重新连接前请审阅移除操作。",
        "托管 MCP 的路徑或權限已更改。重新連線前請審閱移除操作。",
        "管理対象の MCP のパスか権限が変わりました。再接続の前に削除内容を確認してください。",
        "관리 중인 MCP 경로나 권한이 변경되었습니다. 다시 연결하기 전에 삭제할 내용을 검토하세요.",
        "Cambió la ruta o el acceso del MCP gestionado. Revisa la eliminación antes de reconectar."
    ],
    "Suspicious Skill directory. No files changed." => [
        "Skill 目录异常。未更改文件。",
        "Skill 目錄異常。未更改檔案。",
        "Skill のディレクトリが不審です。ファイルは変更していません。",
        "의심스러운 Skill 디렉터리입니다. 변경한 파일이 없습니다.",
        "El directorio de la Skill es sospechoso. No se modificaron archivos."
    ],
    "No managed Sundancer Skill. Review your agent settings manually." => [
        "未找到托管的 Sundancer Skill。请检查 Agent 设置。",
        "未找到托管的 Sundancer Skill。請檢查 Agent 設定。",
        "管理対象の Sundancer Skill がありません。エージェント設定を手動で確認してください。",
        "관리 중인 Sundancer Skill이 없습니다. 에이전트 설정을 직접 확인하세요.",
        "No hay una Skill de Sundancer gestionada. Revisa la configuración del agente."
    ],
    "invalid installation receipt" => [
        "安装回执无效",
        "安裝回執無效",
        "インストール記録が無効です",
        "설치 기록이 올바르지 않습니다",
        "Registro de instalación no válido"
    ],
    "Installation belongs to another workspace or agent." => [
        "此安装属于其他工作区或 Agent。",
        "此安裝屬於其他工作區或 Agent。",
        "別のワークスペースかエージェントのインストールです。",
        "다른 작업 공간이나 에이전트의 설치입니다.",
        "La instalación pertenece a otro espacio de trabajo o agente."
    ],
    "Installed Skill has edits. Back up your files before removing it manually." => [
        "已安装的 Skill 有改动。手动移除前请备份文件。",
        "已安裝的 Skill 有改動。手動移除前請備份檔案。",
        "インストールした Skill は編集されています。ファイルをバックアップしてから手動で削除してください。",
        "설치된 Skill이 수정되었습니다. 파일을 백업한 후 직접 삭제하세요.",
        "La Skill instalada tiene cambios. Haz una copia de los archivos antes de eliminarla a mano."
    ],
    "Extra files found in the Skill. No files changed." => [
        "Skill 中存在额外文件。未更改文件。",
        "Skill 中存在額外檔案。未更改檔案。",
        "Skill に追加ファイルがあります。変更はありません。",
        "Skill에 추가 파일이 있습니다. 변경한 파일이 없습니다.",
        "La Skill contiene archivos adicionales. No se modificó nada."
    ],
    "Keep the independently registered MCP server." => [
        "保留单独注册的 MCP 服务。",
        "保留單獨註冊的 MCP 服務。",
        "個別に登録した MCP サーバーは残します。",
        "별도로 등록한 MCP 서버는 유지합니다.",
        "Se conserva el servidor MCP registrado por separado."
    ],
    "Removes only unchanged managed files. Keeps the agent CLI, login, workers, grants and results." => [
        "只移除内容未变的托管文件。保留 Agent CLI、登录、工作节点、授权和结果。",
        "只移除內容未變的托管檔案。保留 Agent CLI、登入、工作節點、授權和結果。",
        "未変更の管理対象ファイルのみ削除します。CLI、ログイン、ワーカー、許可、結果は残ります。",
        "변경되지 않은 관리 대상 파일만 삭제합니다. CLI, 로그인, 워커, 권한 및 결과는 유지합니다.",
        "Solo se borran los archivos gestionados sin cambios. Se conservan la CLI, la sesión, los nodos, los permisos y los resultados."
    ],
    "Y Remove   Esc Back" => [
        "Y 移除   Esc 返回",
        "Y 移除   Esc 返回",
        "Y 削除   Esc 戻る",
        "Y 삭제   Esc 뒤로",
        "Y Eliminar   Esc Volver"
    ],
    "full with agent stages" => [
        "完整权限，含 Agent 阶段",
        "完整權限，含 Agent 階段",
        "エージェントのステージを含む全権限",
        "에이전트 단계를 포함한 전체 권한",
        "acceso completo con etapas de agentes"
    ],
    "Installation changed during review." => [
        "审阅时安装内容已更改。",
        "審閱時安裝內容已更改。",
        "確認中にインストール内容が変わりました。",
        "검토 중 설치 상태가 변경되었습니다.",
        "La instalación cambió durante la revisión."
    ],
    "MCP server changed. Keeping both MCP and Skill." => [
        "MCP 服务已更改。已保留 MCP 和 Skill。",
        "MCP 服務已更改。已保留 MCP 和 Skill。",
        "MCP サーバーが変わりました。MCP と Skill は両方残します。",
        "MCP 서버가 변경되었습니다. MCP와 Skill을 모두 유지합니다.",
        "El servidor MCP cambió. Se conservan MCP y la Skill."
    ],
    "Agent CLI could not remove the user MCP server." => [
        "Agent CLI 未能移除用户 MCP 服务。",
        "Agent CLI 未能移除使用者 MCP 服務。",
        "エージェント CLI からユーザーの MCP サーバーを削除できませんでした。",
        "에이전트 CLI가 사용자 MCP 서버를 삭제하지 못했습니다.",
        "La CLI del agente no pudo eliminar el servidor MCP del usuario."
    ],
    "MCP server still present. Keeping the Skill." => [
        "MCP 服务仍存在。已保留 Skill。",
        "MCP 服務仍存在。已保留 Skill。",
        "MCP サーバーが残っています。Skill は残します。",
        "MCP 서버가 남아 있어 Skill을 유지합니다.",
        "El servidor MCP sigue presente. Se conserva la Skill."
    ],
    "Skill changed during removal. Keeping files." => [
        "移除时 Skill 已更改。已保留文件。",
        "移除時 Skill 已更改。已保留檔案。",
        "削除中に Skill が変わりました。ファイルを残します。",
        "삭제 중 Skill이 변경되어 파일을 유지합니다.",
        "La Skill cambió durante la eliminación. Se conservan los archivos."
    ],

    // integration
    "Agent executable unavailable." => [
        "Agent 可执行文件不可用。",
        "Agent 可執行檔案不可用。",
        "エージェントの実行ファイルを利用できません。",
        "에이전트 실행 파일을 사용할 수 없습니다.",
        "El ejecutable del agente no está disponible."
    ],
    "Set HOME first." => [
        "请先设置 HOME。",
        "請先設定 HOME。",
        "先に HOME を設定してください。",
        "먼저 HOME을 설정하세요.",
        "Configura HOME primero."
    ],
    "Set a nonempty SUNDANCER_HOME." => [
        "请将 SUNDANCER_HOME 设为非空值。",
        "請將 SUNDANCER_HOME 設為非空值。",
        "SUNDANCER_HOME に空でない値を設定してください。",
        "SUNDANCER_HOME에 빈 값이 아닌 경로를 설정하세요.",
        "Asigna un valor no vacío a SUNDANCER_HOME."
    ],
    "Use absolute, printable paths for the CLI, agent settings and workspace." => [
        "请为 CLI、Agent 设置和工作区指定不含控制字符的绝对路径。",
        "請為 CLI、Agent 設定和工作區指定不含控制字元的絕對路徑。",
        "CLI、エージェント設定、ワークスペースには表示可能な文字の絶対パスを使ってください。",
        "CLI, 에이전트 설정 및 작업 공간에는 출력 가능한 문자로 된 절대 경로를 사용하세요.",
        "Usa rutas absolutas con caracteres imprimibles para la CLI, los ajustes del agente y el espacio de trabajo."
    ],
    "read-only" => [
        "只读",
        "只讀",
        "読み取り専用",
        "읽기 전용",
        "solo lectura"
    ],
    "full" => [
        "完整权限",
        "完整權限",
        "全権限",
        "전체 권한",
        "completo"
    ],
    "Includes the CPU and accelerator benchmark scripts." => [
        "包含 CPU 和加速器基准脚本。",
        "包含 CPU 和加速器基準指令碼。",
        "CPU とアクセラレータのベンチマーク用スクリプトを含みます。",
        "CPU 및 가속기 벤치마크 스크립트가 포함됩니다.",
        "Incluye scripts para medir el rendimiento de la CPU y del acelerador."
    ],
    "Can read shared files, tasks and results." => [
        "可以读取共享文件、任务和结果。",
        "可以讀取共享檔案、任務和結果。",
        "共有ファイル、タスク、結果を読み取れます。",
        "공유 파일, 작업 및 결과를 읽을 수 있습니다.",
        "Puede leer archivos compartidos, tareas y resultados."
    ],
    "Can read shares, run or cancel granted work and spend separately granted agent calls." => [
        "可以读取共享数据、运行或取消已授权任务，还可消耗单独授予的 Agent 调用次数。",
        "可以讀取共享資料、執行或取消已授權任務，還可消耗單獨授予的 Agent 調用次數。",
        "共有内容を読み取り、許可済みタスクを実行・中止し、別途許可したエージェント呼び出しを消費できます。",
        "공유 항목을 읽고, 허가된 작업을 실행하거나 취소하고, 별도로 허가된 에이전트 호출 횟수를 쓸 수 있습니다.",
        "Puede leer recursos compartidos, ejecutar o cancelar tareas autorizadas y consumir llamadas de agente autorizadas por separado."
    ],
    "Can read shared files and results, start granted work and request cancellation." => [
        "可以读取共享文件和结果，启动已授权任务，并请求取消任务。",
        "可以讀取共享檔案和結果，啟動已授權任務，並請求取消任務。",
        "共有ファイルと結果の読み取り、許可済みタスクの開始と中止依頼ができます。",
        "공유 파일과 결과를 읽고 허가된 작업을 시작하거나 취소를 요청할 수 있습니다.",
        "Puede leer archivos compartidos y resultados, iniciar tareas autorizadas y solicitar su cancelación."
    ],
    "No new grants, jobs or model calls. Existing conflicts stop setup." => [
        "不会新增授权、启动作业或调用模型。存在配置冲突时会停止安装。",
        "不會新增授權、啟動作業或調用模型。存在設定衝突時會停止安裝。",
        "新たな許可、ジョブ、モデル呼び出しはありません。競合があれば設定を中止します。",
        "새 권한 부여, 작업 실행 또는 모델 호출이 없습니다. 충돌 시 설정을 중단합니다.",
        "No se crean permisos, trabajos ni llamadas al modelo. Los conflictos detienen la configuración."
    ],
    "Y Connect   Esc Back" => [
        "Y 连接   Esc 返回",
        "Y 連線   Esc 返回",
        "Y 接続   Esc 戻る",
        "Y 연결   Esc 뒤로",
        "Y Conectar   Esc Volver"
    ],
    "Setup changed. Review the connection again." => [
        "设置已变更。请重新审阅连接。",
        "設定已變更。請重新審閱連線。",
        "設定が変わりました。接続内容を再確認してください。",
        "설정이 변경되었습니다. 연결을 다시 검토하세요.",
        "Cambió la configuración. Revisa la conexión de nuevo."
    ],
    "Use a regular skills directory." => [
        "请选择普通的 skills 目录。",
        "請選擇普通的 skills 目錄。",
        "通常の skills ディレクトリを使ってください。",
        "일반 skills 디렉터리를 사용하세요.",
        "Usa un directorio de skills normal."
    ],
    "Skill destination is not a regular directory." => [
        "Skill 目标必须是普通目录。",
        "Skill 目標必須是普通目錄。",
        "Skill の保存先が通常のディレクトリではありません。",
        "Skill 대상이 일반 디렉터리가 아닙니다.",
        "El destino de la Skill no es un directorio normal."
    ],
    "MCP configured but Skill installation failed. Check the destination and retry." => [
        "MCP 已配置，但 Skill 安装失败。请检查目标目录后重试。",
        "MCP 已設定，但 Skill 安裝失敗。請檢查目標目錄後重試。",
        "MCP は設定済みですが、Skill のインストールに失敗しました。保存先を確認して再試行してください。",
        "MCP는 설정됐지만 Skill 설치에 실패했습니다. 대상 경로를 확인한 후 다시 시도하세요.",
        "Se configuró MCP pero falló la instalación de la Skill. Comprueba el destino y vuelve a intentarlo."
    ],
    "Could not inspect Codex MCP settings." => [
        "无法检查 Codex MCP 设置。",
        "無法檢查 Codex MCP 設定。",
        "Codex の MCP 設定を確認できませんでした。",
        "Codex MCP 설정을 확인할 수 없습니다.",
        "No se pudo consultar la configuración MCP de Codex."
    ],
    "Independent MCP entry disappeared. Disconnect this Skill before adding a managed server." => [
        "单独注册的 MCP 条目已消失。请先断开此 Skill，再添加托管服务。",
        "單獨註冊的 MCP 條目已消失。請先斷開此 Skill，再新增托管服務。",
        "個別に登録した MCP が見つかりません。管理対象サーバーを追加する前にこの Skill を切断してください。",
        "별도 MCP 항목이 사라졌습니다. 관리 서버를 추가하기 전에 이 Skill의 연결을 해제하세요.",
        "Desapareció el registro MCP independiente. Desconecta esta Skill antes de añadir un servidor gestionado."
    ],
    "The agent did not confirm the requested MCP registration. Check its user settings." => [
        "Agent 未确认请求的 MCP 注册。请检查用户设置。",
        "Agent 未確認請求的 MCP 註冊。請檢查使用者設定。",
        "エージェントが MCP の登録を確認できませんでした。ユーザー設定を確認してください。",
        "에이전트가 요청한 MCP 등록을 확인하지 못했습니다. 사용자 설정을 확인하세요.",
        "El agente no confirmó el registro MCP solicitado. Revisa sus ajustes de usuario."
    ],

    // actions
    "unclosed quote in /run" => [
        "/run 中的引号未闭合",
        "/run 中的引號未閉合",
        "/run の引用符が閉じていません",
        "/run에 닫히지 않은 따옴표가 있습니다",
        "Comillas sin cerrar en /run"
    ],
    "supply one repeat count" => [
        "请指定一个重复次数",
        "請指定一個重復次數",
        "繰り返し回数は 1 つだけ指定してください",
        "반복 횟수를 하나만 지정하세요",
        "Indica una sola cantidad de repeticiones"
    ],
    "use x5 for five repeats" => [
        "重复五次请用 x5",
        "重復五次請用 x5",
        "5 回繰り返すには x5 を使ってください",
        "5회 반복하려면 x5를 사용하세요",
        "Usa x5 para repetir cinco veces"
    ],
    "saved workflow keeps devices, mode and expected files" => [
        "已保存的工作流会保留设备、模式和预期文件",
        "已儲存的工作流會保留裝置、模式和預期檔案",
        "保存済みワークフローのデバイス、モード、出力ファイルは変更できません",
        "저장된 워크플로의 기기, 모드 및 예상 파일은 유지됩니다",
        "El flujo guardado conserva los dispositivos, el modo y los archivos esperados"
    ],
    "The selected grant is missing on a requested device." => [
        "所选授权在部分指定设备上不可用。",
        "所選授權在部分指定裝置上不可用。",
        "指定デバイスの一部に選択した許可がありません。",
        "요청한 기기 중 일부에 선택한 권한이 없습니다.",
        "Falta el permiso seleccionado en uno de los dispositivos solicitados."
    ],
    "a selected device lacks this grant" => [
        "所选设备缺少此授权",
        "所選裝置缺少此授權",
        "選択したデバイスの一部にこの許可がありません",
        "선택한 기기 중 일부에 이 권한이 없습니다",
        "Falta este permiso en uno de los dispositivos elegidos"
    ],
    "a comparison needs at least two granted devices" => [
        "比较需要至少两台已授权设备",
        "比較需要至少兩台已授權裝置",
        "比較には許可済みのデバイスが 2 台以上必要です",
        "비교하려면 권한이 있는 기기가 2대 이상 필요합니다",
        "La comparación requiere al menos dos dispositivos autorizados"
    ],
    "Saved without execution. Review the file before granting access." => [
        "已保存，尚未执行。授予权限前请审阅文件。",
        "已儲存，尚未執行。授予權限前請審閱檔案。",
        "実行せずに保存しました。許可する前にファイルを確認してください。",
        "실행하지 않고 저장했습니다. 권한을 부여하기 전에 파일을 검토하세요.",
        "Se guardó sin ejecutar. Revisa el archivo antes de conceder acceso."
    ],
    "Model description" => [
        "模型说明",
        "模型說明",
        "モデルによる説明",
        "모델 설명",
        "Descripción del modelo"
    ],
    "Source preview" => [
        "源码预览",
        "原始碼預覽",
        "ソースのプレビュー",
        "소스 미리보기",
        "Vista previa del código"
    ],
    "Only the managed worker in this workspace will change. Active or queued tasks block restart." => [
        "只更改当前工作区托管的工作节点。存在运行中或排队任务时会拒绝重启。",
        "只更改目前工作區托管的工作節點。存在執行中或排隊任務時會拒絕重新啟動。",
        "このワークスペースの管理対象ワーカーだけを変更します。実行中か待機中のタスクがあると再起動できません。",
        "이 작업 공간에서 관리하는 워커만 변경합니다. 실행 또는 대기 중인 작업이 있으면 재시작할 수 없습니다.",
        "Solo cambia el nodo gestionado de este espacio. Las tareas activas o en cola impiden reiniciar."
    ],
    "Connections may briefly drop. Existing identity, grants and results are kept." => [
        "连接可能短暂中断。现有身份、授权和结果会保留。",
        "連線可能短暫中斷。現有身份、授權和結果會保留。",
        "接続が一時的に切れることがあります。ID、許可、結果は保持されます。",
        "연결이 잠시 끊길 수 있습니다. 기존 ID, 권한 및 결과는 유지됩니다.",
        "Puede haber una breve desconexión. Se conservan la identidad, los permisos y los resultados."
    ],
    "No worker is running. Start one in the background." => [
        "当前没有运行中的工作节点。确认后将在后台启动一个。",
        "目前沒有執行中的工作節點。確認後將在後台啟動一個。",
        "ワーカーは停止中です。バックグラウンドで起動してください。",
        "실행 중인 워커가 없습니다. 백그라운드에서 시작하세요.",
        "No hay ningún nodo activo. Inicia uno en segundo plano."
    ],
    "Restart local worker?" => [
        "重启本机工作节点吗？",
        "重新啟動本機工作節點嗎？",
        "ローカルワーカーを再起動しますか？",
        "로컬 워커를 다시 시작할까요?",
        "¿Reiniciar el nodo local?"
    ],
    "Open /pair on the fleet owner." => [
        "请在设备组所有者的设备上打开 /pair。",
        "請在裝置組所有者的裝置上開啟 /pair。",
        "グループの所有者側で /pair を開いてください。",
        "기기 그룹 소유자 쪽에서 /pair를 여세요.",
        "Abre /pair en el dispositivo propietario del grupo."
    ],
    "Pairing cancelled." => [
        "已取消配对。",
        "已取消配對。",
        "ペアリングを中止しました。",
        "페어링이 취소되었습니다.",
        "Vinculación cancelada."
    ],
    "Nearby pairing expired. Open /pair again." => [
        "附近配对已过期。请重新打开 /pair。",
        "附近配對已過期。請重新開啟 /pair。",
        "近くのデバイスとのペアリングが期限切れです。/pair を開き直してください。",
        "근처 기기 페어링이 만료되었습니다. /pair를 다시 여세요.",
        "Caducó la vinculación cercana. Abre /pair de nuevo."
    ],
    "Pairing receipt missing. Check /fleet on both devices before retrying." => [
        "缺少配对回执。重试前请在两端查看 /fleet。",
        "缺少配對回執。重試前請在兩端查看 /fleet。",
        "ペアリングの確認記録がありません。再試行前に両方で /fleet を確認してください。",
        "페어링 확인 기록이 없습니다. 두 기기에서 /fleet을 확인한 후 다시 시도하세요.",
        "Falta el comprobante de vinculación. Consulta /fleet en ambos dispositivos antes de reintentar."
    ],
    "unexpected device identity" => [
        "设备身份不匹配",
        "裝置身份不匹配",
        "デバイスの ID が一致しません",
        "기기 ID가 일치하지 않습니다",
        "Identidad del dispositivo inesperada"
    ],
    "invitation expired" => [
        "邀请已过期",
        "邀請已過期",
        "招待が期限切れです",
        "초대가 만료되었습니다",
        "Invitación caducada"
    ],
    "Stopped waiting. The owner may still see the request until it expires." => [
        "已停止等待。所有者可能仍可看到该申请，直到它过期。",
        "已停止等待。所有者可能仍可看到該申請，直到它過期。",
        "待機を停止しました。期限までは所有者にリクエストが表示されることがあります。",
        "대기를 중지했습니다. 만료될 때까지 소유자에게 요청이 보일 수 있습니다.",
        "Se dejó de esperar. El propietario puede seguir viendo la solicitud hasta que caduque."
    ],
    "Invitation expired. Ask the owner for a new invitation." => [
        "邀请已过期。请向所有者索取新邀请。",
        "邀請已過期。請向所有者索取新邀請。",
        "招待が期限切れです。新しい招待を所有者に依頼してください。",
        "초대가 만료되었습니다. 소유자에게 새 초대를 요청하세요.",
        "La invitación caducó. Pide otra al propietario."
    ],
    "Worker ready. No work authorized." => [
        "工作节点已就绪。未授予工作权限。",
        "工作節點已就緒。未授予工作權限。",
        "ワーカーの準備ができました。実行は許可されていません。",
        "워커가 준비되었습니다. 허가한 작업은 없습니다.",
        "Nodo listo. No se autorizó ninguna tarea."
    ],
    "Usage" => [
        "用量",
        "用量",
        "使用量",
        "사용량",
        "Uso"
    ],
    "Retest   " => [
        "复测   ",
        "復測   ",
        "再テスト   ",
        "재시험   ",
        "Repetir prueba   "
    ],
    "Relative throughput   ·   complete matching groups" => [
        "相对吞吐量   ·   完整匹配的组",
        "相對吞吐量   ·   完整匹配的組",
        "相対スループット   ·   全件揃った一致グループ",
        "상대 처리량   ·   모두 일치하는 그룹",
        "Rendimiento relativo   ·   grupos completos comparables"
    ],
    "Use /drafts ID to review. No model call." => [
        "用 /drafts ID 审阅。不调用模型。",
        "用 /drafts ID 審閱。不調用模型。",
        "/drafts ID で確認できます。モデル呼び出しはありません。",
        "/drafts ID로 검토하세요. 모델 호출은 없습니다.",
        "Revisa con /drafts ID. No se llama al modelo."
    ],
    "No drafts yet. Use /draft sh or /draft python and a goal." => [
        "暂无草稿。请在 /draft sh 或 /draft python 后填写目标。",
        "暫無草稿。請在 /draft sh 或 /draft python 後填寫目標。",
        "下書きはありません。/draft sh または /draft python に目標を続けてください。",
        "아직 초안이 없습니다. /draft sh 또는 /draft python 뒤에 목표를 입력하세요.",
        "Aún no hay borradores. Escribe /draft sh o /draft python seguido de un objetivo."
    ],
    "Local drafts" => [
        "本地草稿",
        "本機草稿",
        "ローカルの下書き",
        "로컬 초안",
        "Borradores locales"
    ],
    "select one mission per plan" => [
        "每个计划请选择一个项目",
        "每個計劃請選擇一個專案",
        "計画ごとにミッションを 1 つ選んでください",
        "계획마다 미션을 하나만 선택하세요",
        "Elige una misión por plan"
    ],

    // alerts
    "expected a regular notification file" => [
        "通知记录必须是普通文件",
        "通知紀錄必須是普通檔案",
        "通知には通常のファイルが必要です",
        "알림에는 일반 파일이 필요합니다",
        "Se esperaba un archivo de notificaciones normal"
    ],
    "While away" => [
        "离开期间",
        "離開期間",
        "不在中の更新",
        "자리 비운 사이",
        "En tu ausencia"
    ],
    "Update" => [
        "新动态",
        "新動態",
        "更新",
        "업데이트",
        "Actualización"
    ],
    "Notifications" => [
        "通知",
        "通知",
        "通知",
        "알림",
        "Notificaciones"
    ],
    "No updates yet." => [
        "暂无新动态。",
        "暫無新動態。",
        "更新はまだありません。",
        "아직 업데이트가 없습니다.",
        "Aún no hay novedades."
    ],
    "Could not save read status. Notifications may reappear." => [
        "无法保存已读状态，通知可能再次出现。",
        "無法儲存已讀狀態，通知可能再次出現。",
        "既読状態を保存できませんでした。通知が再表示される場合があります。",
        "읽음 상태를 저장하지 못했습니다. 알림이 다시 나타날 수 있습니다.",
        "No se guardó el estado de lectura. Pueden volver a aparecer notificaciones."
    ],

    // availability
    "1 attempt left" => [
        "剩余 1 次",
        "剩餘 1 次",
        "残り 1 回",
        "1회 남음",
        "Queda 1 intento"
    ],
    "uncapped" => [
        "不限次数",
        "不限次數",
        "制限なし",
        "제한 없음",
        "sin límite"
    ],

    // containers
    "BoxLite found" => [
        "已找到 BoxLite",
        "已找到 BoxLite",
        "BoxLite 検出済み",
        "BoxLite 감지됨",
        "BoxLite detectado"
    ],
    "BoxLite missing" => [
        "未找到 BoxLite",
        "未找到 BoxLite",
        "BoxLite が見つかりません",
        "BoxLite 없음",
        "Falta BoxLite"
    ],
    "Offline guest   ·   1 vCPU   ·   256 MiB" => [
        "离线虚拟机   ·   1 vCPU   ·   256 MiB",
        "離線虛擬機   ·   1 vCPU   ·   256 MiB",
        "オフラインゲスト   ·   1 vCPU   ·   256 MiB",
        "오프라인 게스트   ·   1 vCPU   ·   256 MiB",
        "Sistema invitado sin red   ·   1 vCPU   ·   256 MiB"
    ],
    "Use /microvm PATH with a trusted local Linux OCI image directory. Use /microvm off for native tasks." => [
        "用 /microvm 路径 选择可信的本地 Linux OCI 镜像目录。用 /microvm off 切换为原生执行。",
        "用 /microvm 路徑 選擇可信的本機 Linux OCI 映像檔目錄。用 /microvm off 切換為原生執行。",
        "/microvm PATH には信頼できるローカル Linux OCI イメージのディレクトリを指定してください。ネイティブ実行に戻すには /microvm off を使います。",
        "/microvm PATH에 신뢰하는 로컬 Linux OCI 이미지 디렉터리를 지정하세요. 네이티브 작업은 /microvm off로 전환하세요.",
        "Indica un directorio local de imagen OCI de Linux de confianza con /microvm PATH. Vuelve a la ejecución nativa con /microvm off."
    ],
    "BoxLite · experimental" => [
        "BoxLite · 实验性",
        "BoxLite · 實驗性",
        "BoxLite · 実験的",
        "BoxLite · 실험용",
        "BoxLite · experimental"
    ],
    "Use /microvm PATH" => [
        "用法 /microvm 路径",
        "用法 /microvm 路徑",
        "/microvm PATH を使ってください",
        "/microvm PATH를 사용하세요",
        "Usa /microvm PATH"
    ],
    "Use /docker, /docker image NAME, /docker container NAME or /docker native" => [
        "用 /docker、/docker image 名称、/docker container 名称 或 /docker native",
        "用 /docker、/docker image 名稱、/docker container 名稱 或 /docker native",
        "/docker、/docker image NAME、/docker container NAME、/docker native のいずれかを使用してください",
        "/docker, /docker image NAME, /docker container NAME 또는 /docker native를 사용하세요",
        "Usa /docker, /docker image NAME, /docker container NAME o /docker native"
    ],
    "Execution for new local grants" => [
        "新本机授权的执行环境",
        "新本機授權的執行環境",
        "新しいローカル許可の実行環境",
        "새 로컬 권한의 실행 환경",
        "Ejecución de nuevos permisos locales"
    ],
    "Native" => [
        "原生",
        "原生",
        "ネイティブ",
        "네이티브",
        "Nativo"
    ],
    "Host permissions" => [
        "使用主机权限",
        "使用主機權限",
        "ホストの権限",
        "호스트 권한",
        "Permisos del host"
    ],
    "Fresh · offline" => [
        "新建 · 离线",
        "新建 · 離線",
        "新規 · オフライン",
        "새 컨테이너 · 오프라인",
        "Nuevo · sin red"
    ],
    "Running · shared" => [
        "运行中 · 共享",
        "執行中 · 共享",
        "実行中 · 共有",
        "실행 중 · 공유",
        "Activo · compartido"
    ],

    // conversation
    "Asking the master agent…" => [
        "正在询问主 Agent…",
        "正在詢問主 Agent…",
        "メインエージェントに問い合わせ中…",
        "주 에이전트에 질문 중…",
        "Consultando al agente principal…"
    ],
    "Checking grants and devices…" => [
        "正在检查授权和设备…",
        "正在檢查授權和裝置…",
        "許可とデバイスを確認中…",
        "권한과 기기 확인 중…",
        "Comprobando permisos y dispositivos…"
    ],
    "Starting the reviewed plan…" => [
        "正在启动已审阅的计划…",
        "正在啟動已審閱的計劃…",
        "確認済みの計画を開始中…",
        "검토한 계획 시작 중…",
        "Iniciando el plan revisado…"
    ],
    "Closing the plan…" => [
        "正在关闭计划…",
        "正在關閉計劃…",
        "計画を閉じています…",
        "계획 닫는 중…",
        "Cerrando el plan…"
    ],
    "Y This chat   O Once   Esc Back" => [
        "Y 本次对话   O 仅这条   Esc 返回",
        "Y 本次對話   O 僅這則   Esc 返回",
        "Y この会話   O 今回のみ   Esc 戻る",
        "Y 이 대화   O 한 번만   Esc 뒤로",
        "Y Este chat   O Una vez   Esc Volver"
    ],
    "Y Analyze   O Once   Esc Cancel" => ["Y 分析   O 仅这条   Esc 取消","Y 分析   O 僅這則   Esc 取消","Y 分析   O 今回のみ   Esc","Y 분석   O 한 번만   Esc","Y Analizar   O Una vez   Esc"],
    "Next questions for this run and these models send on Enter without stderr. O sends once." => [
        "同一运行、同一组模型的后续提问按回车直接发送，不附加错误日志。按 O 仅发这条。",
        "相同執行和模型的後續問題按 Enter 直接傳送，不附錯誤記錄。按 O 僅限這則。",
        "同じ実行とモデルへの次の質問は Enter でエラー出力を除いて送信します。O は今回のみです。",
        "같은 실행과 모델로 이어지는 질문은 Enter로 오류 로그 없이 보냅니다. O는 한 번만 보냅니다.",
        "Para esta ejecución y estos modelos, Enter enviará las próximas preguntas sin stderr. O envía solo una vez."
    ],
    "Y Start   Esc Keep for later" => [
        "Y 启动   Esc 稍后处理",
        "Y 啟動   Esc 稍後處理",
        "Y 開始   Esc 後で確認",
        "Y 시작   Esc 나중에",
        "Y Iniciar   Esc Dejar para después"
    ],
    "Y Decline plan   Esc Back" => [
        "Y 拒绝计划   Esc 返回",
        "Y 拒絕計劃   Esc 返回",
        "Y 計画を却下   Esc 戻る",
        "Y 계획 거절   Esc 뒤로",
        "Y Rechazar plan   Esc Volver"
    ],
    "Esc Back" => [
        "Esc 返回",
        "Esc 返回",
        "Esc 戻る",
        "Esc 뒤로",
        "Esc Volver"
    ],
    "The device list changed. Review your message again." => [
        "设备列表已变更，请重新确认消息。",
        "裝置清單已變更，請重新確認訊息。",
        "デバイス一覧が変わりました。メッセージを再確認してください。",
        "기기 목록이 변경되었습니다. 메시지를 다시 확인하세요.",
        "Cambió la lista de dispositivos. Revisa tu mensaje de nuevo."
    ],
    "Draft ready   ·   Keep talking, /plan to review or /dismiss" => [
        "方案已生成   ·   可继续对话、/plan 审阅或 /dismiss 放弃",
        "方案已生成   ·   可繼續對話、/plan 審閱或 /dismiss 放棄",
        "下書きができました   ·   会話を続けるか /plan で確認、/dismiss で却下",
        "초안 준비 완료   ·   대화 계속, /plan 검토, /dismiss 거절",
        "Borrador listo   ·   sigue hablando, revisa con /plan o descarta con /dismiss"
    ],
    "Plan declined. No work started." => [
        "已拒绝计划。未启动任务。",
        "已拒絕計劃。未啟動任務。",
        "計画を却下しました。タスクは開始していません。",
        "계획을 거절했습니다. 시작한 작업이 없습니다.",
        "Plan rechazado. No se inició ninguna tarea."
    ],
    "no proposed plan" => [
        "暂无提案",
        "暫無提案",
        "提案された計画はありません",
        "제안된 계획이 없습니다",
        "No hay ningún plan propuesto"
    ],
    "Mission chats" => [
        "项目对话",
        "專案對話",
        "ミッションの会話",
        "미션 대화",
        "Conversaciones de misión"
    ],
    "Start a conversation with /chat MISSION." => [
        "用 /chat MISSION 开始对话。",
        "用 /chat MISSION 開始對話。",
        "/chat MISSION で会話を始められます。",
        "/chat MISSION으로 대화를 시작하세요.",
        "Inicia una conversación con /chat MISSION."
    ],
    "Mission chats   /   newest first" => [
        "项目对话   /   最近更新在前",
        "專案對話   /   最近更新在前",
        "ミッションの会話   /   新しい順",
        "미션 대화   /   최신순",
        "Conversaciones de misión   /   recientes primero"
    ],
    "current" => [
        "当前",
        "目前",
        "現在",
        "현재",
        "actual"
    ],
    "1 turn" => [
        "1 轮对话",
        "1 輪對話",
        "1 ターン",
        "대화 1회",
        "1 turno"
    ],
    "finish the current request first" => [
        "请先等待当前请求完成",
        "請先等待目前請求完成",
        "現在のリクエストが完了するまでお待ちください",
        "현재 요청이 완료될 때까지 기다리세요",
        "Espera a que termine la solicitud actual"
    ],
    "Mission chat closed. Use /chat MISSION to return." => [
        "已退出项目对话。输入 /chat MISSION 返回。",
        "已離開專案對話。輸入 /chat MISSION 返回。",
        "ミッションの会話を閉じました。/chat MISSION で戻れます。",
        "미션 대화를 닫았습니다. /chat MISSION으로 돌아가세요.",
        "Conversación cerrada. Vuelve con /chat MISSION."
    ],
    "Ask a question or describe work. You review each plan before it runs." => [
        "提问或描述要完成的工作。每个计划执行前都需要你确认。",
        "提問或描述要完成的工作。每個計劃執行前都需要你確認。",
        "質問するか作業内容を説明してください。各計画は実行前に確認できます。",
        "질문하거나 작업을 설명하세요. 모든 계획은 실행 전에 검토합니다.",
        "Haz una pregunta o describe el trabajo. Revisarás cada plan antes de ejecutarlo."
    ],
    "select one valid mission" => [
        "请选择一个有效项目",
        "請選擇一個有效專案",
        "有効なミッションを 1 つ選んでください",
        "유효한 미션을 하나 선택하세요",
        "Elige una misión válida"
    ],
    "design uses local CLIs only" => [
        "实验设计仅使用本机 CLI",
        "實驗設計僅使用本機 CLI",
        "設計ではローカル CLI のみ利用できます",
        "설계에는 로컬 CLI만 사용할 수 있습니다",
        "El diseño solo admite CLI locales"
    ],
    "no available local master, check /setup and /usage" => [
        "本机没有可用的主 Agent，请查看 /setup 和 /usage",
        "本機沒有可用的主 Agent，請查看 /setup 和 /usage",
        "利用可能なローカルのメインエージェントがありません。/setup と /usage を確認してください",
        "사용 가능한 로컬 주 에이전트가 없습니다. /setup과 /usage를 확인하세요",
        "No hay agente principal local disponible. Consulta /setup y /usage"
    ],
    "CLI default" => [
        "CLI 默认值",
        "CLI 預設值",
        "CLI の既定値",
        "CLI 기본값",
        "Predeterminado de la CLI"
    ],
    "Send recent mission Q&A, device aliases, hardware, grant options and result summaries. May use paid quota." => [
        "将发送本项目近期问答、设备昵称、硬件、可用授权和结果摘要。可能消耗付费额度。",
        "將傳送本專案近期問答、裝置暱稱、硬體、可用授權和結果摘要。可能消耗付費額度。",
        "最近のミッションの質疑応答、デバイスの別名、ハードウェア、許可の選択肢、結果の要約を送信します。有料枠を消費する場合があります。",
        "미션의 최근 문답, 기기 별칭, 하드웨어, 권한 옵션 및 결과 요약을 전송합니다. 유료 할당량이 소모될 수 있습니다.",
        "Se envían las preguntas y respuestas recientes de la misión, alias de dispositivos, hardware, opciones de permisos y resúmenes de resultados. Puede consumir cuota de pago."
    ],
    "Up to 3 calls per message. The model can request directory listings and file text. No writes or shell." => [
        "每条消息最多调用 3 次。模型可请求目录列表和文本内容，不能写入或使用终端。",
        "每條訊息最多調用 3 次。模型可請求目錄清單和文字內容，不能寫入或使用終端機。",
        "1 メッセージあたり最大 3 回呼び出します。モデルはディレクトリ一覧とファイルのテキストを要求できます。書き込みとシェルは利用できません。",
        "메시지당 최대 3회 호출합니다. 모델이 디렉터리 목록과 파일 내용을 요청할 수 있습니다. 쓰기와 셸 실행은 허용되지 않습니다.",
        "Hasta 3 llamadas por mensaje. El modelo puede solicitar listados de directorios y texto de archivos. Sin escritura ni acceso a la terminal."
    ],
    "One call per message. Workspace files are private. Use /trust for read access." => [
        "每条消息调用一次。工作目录文件不会发送。可用 /trust 开启只读访问。",
        "每條訊息調用一次。工作目錄檔案不會傳送。可用 /trust 開啟只讀訪問。",
        "メッセージごとに 1 回呼び出します。ファイルは非公開です。/trust で読み取りを許可できます。",
        "메시지당 한 번 호출합니다. 작업 공간 파일은 비공개입니다. /trust로 읽기를 허용하세요.",
        "Una llamada por mensaje. Los archivos son privados. Usa /trust para permitir la lectura."
    ],
    "Next messages in this scope send on Enter. O sends text once. No work starts." => [
        "同一范围内后续消息按回车直接发送。按 O 仅发送本条文本。不会启动任务。",
        "相同範圍的後續訊息按 Enter 直接傳送。按 O 僅傳送本則文字。不會啟動任務。",
        "同じ範囲の次のメッセージは Enter で送信します。O は今回のテキストのみ。タスクは開始しません。",
        "같은 범위의 다음 메시지는 Enter로 보냅니다. O는 이번 텍스트만 보냅니다. 작업은 시작하지 않습니다.",
        "Enter enviará los próximos mensajes en este ámbito. O envía texto una vez. No se inicia ninguna tarea."
    ],
    "Ask the master agent?" => [
        "要询问主 Agent 吗？",
        "要詢問主 Agent 嗎？",
        "メインエージェントに質問しますか？",
        "주 에이전트에게 질문할까요?",
        "¿Consultar al agente principal?"
    ],
    "open /chat MISSION first" => [
        "请先用 /chat MISSION 打开对话",
        "請先用 /chat MISSION 開啟對話",
        "先に /chat MISSION を開いてください",
        "먼저 /chat MISSION을 여세요",
        "Abre /chat MISSION primero"
    ],
    "plan already accepted" => [
        "计划已接受",
        "計劃已接受",
        "計画は承認済みです",
        "이미 승인한 계획입니다",
        "El plan ya se aceptó"
    ],
    "Decline master plan?" => [
        "要拒绝主 Agent 的计划吗？",
        "要拒絕主 Agent 的計劃嗎？",
        "メインエージェントの計画を却下しますか？",
        "주 에이전트의 계획을 거절할까요?",
        "¿Rechazar el plan principal?"
    ],

    // device
    "Local nickname" => [
        "本地昵称",
        "本機暱稱",
        "ローカルの別名",
        "로컬 별칭",
        "Alias local"
    ],
    "1–22 letters, digits, - or _" => [
        "1–22 个英文字母、数字、- 或 _",
        "1–22 個英文字母、數字、- 或 _",
        "半角英数字、-、_ で 1～22 文字",
        "영문, 숫자, - 또는 _ 1~22자",
        "De 1 a 22 letras, dígitos, - o _"
    ],
    "Enter Save   Esc Back" => [
        "Enter 保存   Esc 返回",
        "Enter 儲存   Esc 返回",
        "Enter 保存   Esc 戻る",
        "Enter 저장   Esc 뒤로",
        "Enter Guardar   Esc Volver"
    ],
    "No local worker response. Press S to review starting one." => [
        "本机工作节点没有响应。按 S 查看启动选项。",
        "本機工作節點沒有回應。按 S 查看啟動選項。",
        "ローカルワーカーから応答がありません。S で起動内容を確認します。",
        "로컬 워커가 응답하지 않습니다. S로 시작 내용을 검토하세요.",
        "El nodo local no responde. Pulsa S para revisar el inicio."
    ],
    "Check /node on the other device. If its address changed, press F to enter a new route." => [
        "请在另一台设备上检查 /node。如果地址已变更，按 F 填写新地址。",
        "請在另一台裝置上檢查 /node。如果位址已變更，按 F 填寫新位址。",
        "相手側で /node を確認してください。アドレスが変わった場合は F で新しい経路を入力します。",
        "상대 기기에서 /node를 확인하세요. 주소가 바뀌었다면 F로 새 경로를 입력하세요.",
        "Comprueba /node en el otro dispositivo. Si cambió su dirección, pulsa F para indicar una ruta nueva."
    ],
    "N Rename   ·   F Route" => [
        "N 改名   ·   F 地址",
        "N 改名   ·   F 位址",
        "N 名前変更   ·   F 経路",
        "N 이름 변경   ·   F 경로",
        "N Renombrar   ·   F Ruta"
    ],
    "S Start   R Retry   Esc" => [
        "S 启动   R 重试   Esc",
        "S 啟動   R 重試   Esc",
        "S 起動   R 再試行   Esc",
        "S 시작   R 재시도   Esc",
        "S Iniciar   R Reintentar   Esc"
    ],
    "N Name   F Route   R Retry   Esc" => [
        "N 改名   F 地址   R 重试   Esc",
        "N 改名   F 位址   R 重試   Esc",
        "N 名前   F 経路   R 再試行   Esc",
        "N 이름   F 경로   R 재시도   Esc",
        "N Nombre   F Ruta   R Reintentar   Esc"
    ],
    "Invitation only   ·   use M in /pair." => [
        "仅支持邀请配对   ·   在 /pair 中按 M。",
        "僅支援邀請配對   ·   在 /pair 中按 M。",
        "招待のみ対応   ·   /pair で M を押してください。",
        "초대만 가능   ·   /pair에서 M을 누르세요.",
        "Solo invitación   ·   pulsa M en /pair."
    ],
    "Press U to review restarting the local worker." => [
        "按 U 确认重启本机工作节点。",
        "按 U 確認重新啟動本機工作節點。",
        "U でローカルワーカーの再起動を確認します。",
        "U로 로컬 워커 재시작을 검토하세요.",
        "Pulsa U para revisar el reinicio del nodo local."
    ],
    "Use /restart on that device after active work finishes." => [
        "请在该设备上等待任务完成，再输入 /restart。",
        "請在該裝置上等待任務完成，再輸入 /restart。",
        "実行中のタスクが終わったら相手側で /restart を使ってください。",
        "작업이 끝나면 해당 기기에서 /restart를 사용하세요.",
        "Usa /restart en ese dispositivo al terminar las tareas activas."
    ],
    "N Rename   ·   T Tasks   ·   G Grants" => [
        "N 改名   ·   T 任务   ·   G 授权",
        "N 改名   ·   T 任務   ·   G 授權",
        "N 名前変更   ·   T タスク   ·   G 許可",
        "N 이름 변경   ·   T 작업   ·   G 권한",
        "N Renombrar   ·   T Tareas   ·   G Permisos"
    ],
    "none available" => [
        "暂无可用项",
        "暫無可用項",
        "利用可能なものなし",
        "사용 가능 항목 없음",
        "ninguno disponible"
    ],
    "Grant expired or spent. Press A to request new access." => [
        "授权已过期或次数已用完。按 A 重新申请。",
        "授權已過期或次數已用完。按 A 重新申請。",
        "許可の期限切れか回数切れです。A で再申請できます。",
        "권한이 만료되었거나 소진되었습니다. A로 다시 요청하세요.",
        "Permiso caducado o agotado. Pulsa A para solicitar otro."
    ],
    "No usable program. Press A to prepare a request for review." => [
        "当前项目没有可用程序。按 A 准备授权申请。",
        "目前專案沒有可用程式。按 A 準備授權申請。",
        "利用できるプログラムがありません。A で申請を準備し、内容を確認できます。",
        "사용 가능한 프로그램이 없습니다. A로 검토할 요청을 준비하세요.",
        "No hay programas disponibles. Pulsa A para preparar una solicitud."
    ],
    "Recent tasks" => [
        "最近任务",
        "最近任務",
        "最近のタスク",
        "최근 작업",
        "Tareas recientes"
    ],
    "No visible tasks." => [
        "没有可见任务。",
        "沒有可見任務。",
        "表示できるタスクはありません。",
        "표시할 작업이 없습니다.",
        "No hay tareas visibles."
    ],
    "T Tasks  G Grants  R Refresh  Esc" => [
        "T 任务  G 授权  R 刷新  Esc",
        "T 任務  G 授權  R 重新整理  Esc",
        "T タスク  G 許可  R 更新  Esc",
        "T 작업  G 권한  R 새로고침  Esc",
        "T Tareas  G Permisos  R Actualizar  Esc"
    ],
    "G Grants   A Request   T Tasks   R Refresh   Esc" => [
        "G 授权   A 申请   T 任务   R 刷新   Esc",
        "G 授權   A 申請   T 任務   R 重新整理   Esc",
        "G 許可   A 申請   T タスク   R 更新   Esc",
        "G 권한   A 요청   T 작업   R 새로고침   Esc",
        "G Permisos   A Solicitar   T Tareas   R Actualizar   Esc"
    ],
    "N Rename   G Grants   A Request   T Tasks   R Refresh   Esc" => [
        "N 改名   G 授权   A 申请   T 任务   R 刷新   Esc",
        "N 改名   G 授權   A 申請   T 任務   R 重新整理   Esc",
        "N 名前変更   G 許可   A 申請   T タスク   R 更新   Esc",
        "N 이름 변경   G 권한   A 요청   T 작업   R 새로고침   Esc",
        "N Renombrar   G Permisos   A Solicitar   T Tareas   R Actualizar   Esc"
    ],
    "device is no longer paired" => [
        "设备已解除配对",
        "裝置已解除配對",
        "ペアリングが解除されています",
        "페어링이 해제된 기기입니다",
        "El dispositivo ya no está vinculado"
    ],
    "Device name updated." => [
        "已更新设备名称。",
        "已更新裝置名稱。",
        "デバイス名を更新しました。",
        "기기 이름을 변경했습니다.",
        "Nombre del dispositivo actualizado."
    ],
    "Add HOST:PORT, then press Enter to verify the device." => [
        "请补全 HOST:PORT，再按 Enter 验证设备。",
        "請補全 HOST:PORT，再按 Enter 驗證裝置。",
        "HOST:PORT を入力し、Enter でデバイスを確認してください。",
        "HOST:PORT를 입력하고 Enter로 기기를 확인하세요.",
        "Escribe HOST:PORT y pulsa Enter para verificar el dispositivo."
    ],
    "Start local worker?" => [
        "要启动本机工作节点吗？",
        "要啟動本機工作節點嗎？",
        "ローカルワーカーを起動しますか？",
        "로컬 워커를 시작할까요?",
        "¿Iniciar el nodo local?"
    ],
    "Allow paired devices to contact this workspace using their existing grants." => [
        "允许已配对设备按已有授权访问此工作区。",
        "允許已配對裝置按已有授權訪問此工作區。",
        "ペアリング済みデバイスが既存の許可を使ってこのワークスペースに接続できるようにします。",
        "페어링된 기기가 기존 권한으로 이 작업 공간에 연결하도록 허용합니다.",
        "Permite que los dispositivos vinculados se conecten a este espacio con sus permisos actuales."
    ],
    "The worker stays online when this terminal closes." => [
        "关闭终端后，工作节点会继续在线。",
        "關閉終端機後，工作節點會繼續上線。",
        "ターミナルを閉じてもワーカーはオンラインのままです。",
        "터미널을 닫아도 워커는 온라인 상태를 유지합니다.",
        "El nodo seguirá en línea al cerrar esta terminal."
    ],
    "Device details" => [
        "设备详情",
        "裝置詳情",
        "デバイスの詳細",
        "기기 세부 정보",
        "Detalles del dispositivo"
    ],
    "this device" => [
        "本机",
        "本機",
        "このデバイス",
        "이 기기",
        "este dispositivo"
    ],
    "online" => [
        "在线",
        "上線",
        "オンライン",
        "온라인",
        "en línea"
    ],
    "unreachable" => [
        "无法连接",
        "無法連線",
        "接続不可",
        "연결 불가",
        "inaccesible"
    ],
    "paired" => [
        "已配对",
        "已配對",
        "ペアリング済み",
        "페어링됨",
        "vinculado"
    ],

    // diagnostics
    "Grant expired or spent. Check /grants or use /request to ask for another run." => [
        "授权已过期或次数已用完。请检查 /grants 或用 /request 重新申请。",
        "授權已過期或次數已用完。請檢查 /grants 或用 /request 重新申請。",
        "許可の期限切れか回数切れです。/grants を確認するか /request で再申請してください。",
        "권한이 만료되었거나 소진되었습니다. /grants로 확인하거나 /request로 다시 요청하세요.",
        "Permiso caducado o agotado. Consulta /grants o solicita otra ejecución con /request."
    ],
    "Access denied. Verify /fleet and /grants on the worker." => [
        "未获授权。请在工作节点检查 /fleet 和 /grants。",
        "未獲授權。請在工作節點檢查 /fleet 和 /grants。",
        "アクセスが拒否されました。ワーカーで /fleet と /grants を確認してください。",
        "접근이 거부되었습니다. 워커에서 /fleet과 /grants를 확인하세요.",
        "Acceso denegado. Comprueba /fleet y /grants en el nodo."
    ],
    "Check the original task in /tasks before choosing a new ID." => [
        "请先在 /tasks 核对原任务，再选择新的 ID。",
        "請先在 /tasks 核對原任務，再選擇新的 ID。",
        "新しい ID を選ぶ前に /tasks で元のタスクを確認してください。",
        "새 ID를 선택하기 전에 /tasks에서 원래 작업을 확인하세요.",
        "Revisa la tarea original en /tasks antes de elegir otro ID."
    ],
    "Verification failed. Recheck the result and its receipt." => [
        "校验失败。请重新核对结果和回执。",
        "驗證失敗。請重新核對結果和回執。",
        "検証に失敗しました。結果と受領記録を再確認してください。",
        "검증에 실패했습니다. 결과와 수신 기록을 다시 확인하세요.",
        "Falló la verificación. Vuelve a comprobar el resultado y su comprobante."
    ],
    "Worker busy. Check /device and retry after active work finishes." => [
        "工作节点忙。用 /device 查看，等当前工作完成后重试。",
        "工作節點忙。用 /device 查看，等目前工作完成後重試。",
        "ワーカーがビジーです。/device を確認し、実行中のタスクの完了後に再試行してください。",
        "워커가 사용 중입니다. /device로 확인하고 작업이 끝나면 다시 시도하세요.",
        "Nodo ocupado. Consulta /device y reintenta al terminar las tareas activas."
    ],
    "worker has queued tasks or an active agent call. Wait for them to finish before restarting" => [
        "工作节点有排队任务或正在调用 Agent，请等待完成后再重启。",
        "工作節點有排隊任務或正在調用 Agent，請等待完成後再重新啟動。",
        "待機中のタスクか実行中のエージェント呼び出しがあります。完了してから再起動してください。",
        "대기 중인 작업이나 진행 중인 에이전트 호출이 있습니다. 완료된 후 다시 시작하세요.",
        "Hay tareas en cola o una llamada de agente activa. Espera a que terminen antes de reiniciar."
    ],
    "worker has active tasks. Wait for them to finish before restarting" => [
        "工作节点有运行中的任务。用 /tasks @local 查看，等任务结束后再重启。",
        "工作節點有執行中的任務。用 /tasks @local 查看，等任務結束後再重新啟動。",
        "実行中のタスクがあります。完了してから再起動してください。",
        "워커에 실행 중인 작업이 있습니다. 끝나면 다시 시작하세요.",
        "Hay tareas activas en el nodo. Espera a que terminen antes de reiniciar."
    ],
    "no pending plan" => [
        "当前项目没有待审计划。用 /chats 查看其他项目。",
        "目前專案沒有待審計劃。用 /chats 查看其他專案。",
        "確認待ちの計画はありません。/chats で他のミッションを確認できます。",
        "검토 대기 중인 계획이 없습니다. /chats로 다른 미션을 확인하세요.",
        "No hay planes pendientes. Consulta otras misiones en /chats."
    ],
    "invalid mission" => [
        "项目名称无效。请使用英文字母、数字、短横线或下划线。",
        "專案名稱無效。請使用英文字母、數字、短橫線或下划線。",
        "ミッション名が無効です。半角英数字、-、_ を使ってください。",
        "미션 이름이 올바르지 않습니다. 영문, 숫자, - 또는 _를 사용하세요.",
        "Misión no válida. Usa letras, dígitos, guiones o guiones bajos."
    ],
    "another local worker change is in progress" => [
        "已有工作节点变更正在进行，请稍后重试。",
        "已有工作節點變更正在進行，請稍後重試。",
        "別のローカルワーカー変更が進行中です",
        "로컬 워커 설정 변경이 이미 진행 중입니다",
        "Ya hay un cambio en curso en el nodo local"
    ],
    "agent timed out" => [
        "Agent 已超时。请用 /usage 核对调用状态。",
        "Agent 已逾時。請用 /usage 核對調用狀態。",
        "エージェントがタイムアウトしました。/usage で呼び出しを確認してください。",
        "에이전트 요청 시간이 초과되었습니다. /usage로 호출 상태를 확인하세요.",
        "El agente agotó el tiempo de espera. Consulta /usage."
    ],
    "Action incomplete" => [
        "操作未完成",
        "操作未完成",
        "操作を完了できませんでした",
        "작업을 완료하지 못했습니다",
        "Operación incompleta"
    ],
    "script grant expired, changed or spent. Check /grants and use /request for a new approval." => [
        "脚本授权已过期、变更或用完。请检查 /grants，用 /request 重新申请。",
        "指令碼授權已過期、變更或用完。請檢查 /grants，用 /request 重新申請。",
        "スクリプトの許可が期限切れ、変更済み、または回数切れです。/grants を確認し /request で再申請してください。",
        "스크립트 권한이 만료, 변경 또는 소진되었습니다. /grants로 확인하고 /request로 다시 요청하세요.",
        "El permiso del script caducó, cambió o se agotó. Consulta /grants y pide otro con /request."
    ],
    "worker unreachable or busy. Check /device, then /node on the worker." => [
        "工作节点无法连接或正忙。请先用 /device 检查，再在工作节点查看 /node。",
        "工作節點無法連線或正忙。請先用 /device 檢查，再在工作節點查看 /node。",
        "ワーカーに接続できないかビジーです。/device を確認し、ワーカーで /node を確認してください。",
        "워커에 연결할 수 없거나 사용 중입니다. /device와 워커의 /node를 확인하세요.",
        "Nodo inaccesible u ocupado. Comprueba /device y luego /node en el nodo."
    ],
    "grant denied, missing or worker unsupported. Check /device for versions and /grants for access." => [
        "缺少授权、授权被拒或工作节点不支持。用 /device 核对版本，/grants 核对权限。",
        "缺少授權、授權被拒或工作節點不支援。用 /device 核對版本，/grants 核對權限。",
        "許可がないか拒否された、またはワーカーが未対応です。/device でバージョン、/grants で許可を確認してください。",
        "권한이 거부되었거나 없거나 워커가 지원하지 않습니다. /device로 버전을, /grants로 권한을 확인하세요.",
        "Permiso denegado, ausente o no compatible. Revisa versiones en /device y permisos en /grants."
    ],
    "analysis grant changed or spent. Review sundancer agent allow on that device." => [
        "分析授权已变更或用完。在对方设备上检查 sundancer agent allow。",
        "分析授權已變更或用完。在對方裝置上檢查 sundancer agent allow。",
        "分析の許可が変更済みか回数切れです。対象デバイスで sundancer agent allow を確認してください。",
        "분석 권한이 변경되었거나 소진되었습니다. 해당 기기에서 sundancer agent allow를 확인하세요.",
        "El permiso de análisis cambió o se agotó. Revisa sundancer agent allow en ese dispositivo."
    ],
    "agent CLI unavailable. Check /setup on that device." => [
        "Agent CLI 不可用。请在对方设备上检查 /setup。",
        "Agent CLI 不可用。請在對方裝置上檢查 /setup。",
        "エージェント CLI が利用できません。対象デバイスで /setup を確認してください。",
        "에이전트 CLI를 사용할 수 없습니다. 해당 기기에서 /setup을 확인하세요.",
        "CLI del agente no disponible. Consulta /setup en ese dispositivo."
    ],
    "agent quota exhausted. Check /usage for reset times." => [
        "Agent 额度已用完。用 /usage 查看重置时间。",
        "Agent 額度已用完。用 /usage 查看重設時間。",
        "エージェントの利用枠を使い切りました。/usage でリセット時刻を確認してください。",
        "에이전트 할당량을 소진했습니다. /usage로 초기화 시간을 확인하세요.",
        "Cuota del agente agotada. Consulta el próximo reinicio de cuota en /usage."
    ],
    "arguments or outputs outside grant. Compare with /grants." => [
        "参数或输出超出授权范围。请与 /grants 核对。",
        "參數或輸出超出授權範圍。請與 /grants 核對。",
        "引数か出力が許可範囲外です。/grants と照合してください。",
        "인수 또는 출력이 허용 범위를 벗어났습니다. /grants와 비교하세요.",
        "Argumentos o salidas fuera del permiso. Compara con /grants."
    ],
    "script digest mismatch. Review the source before requesting access." => [
        "脚本摘要不一致。重新申请前请审阅源码。",
        "指令碼摘要不一致。重新申請前請審閱原始碼。",
        "スクリプトのハッシュが一致しません。申請前にソースを確認してください。",
        "스크립트 해시가 일치하지 않습니다. 권한을 요청하기 전에 소스를 검토하세요.",
        "El hash del script no coincide. Revisa el código antes de solicitar acceso."
    ],
    "awaiting the original worker, no new attempt. Check /device." => [
        "等待原工作节点恢复，不会重复提交。请检查 /device。",
        "等待原工作節點恢復，不會重復提交。請檢查 /device。",
        "元のワーカーを待機中です。再試行はしていません。/device を確認してください。",
        "원래 워커를 기다리는 중입니다. 새로 시도하지 않았습니다. /device를 확인하세요.",
        "Se espera al nodo original sin otro intento. Consulta /device."
    ],
    "platform mismatch" => [
        "操作系统或架构不匹配",
        "作業系統或架構不匹配",
        "プラットフォームが一致しません",
        "플랫폼 불일치",
        "plataforma incompatible"
    ],
    "insufficient or unknown CPU count" => [
        "CPU 数量不足或未知",
        "CPU 數量不足或未知",
        "CPU 数が不足または不明",
        "CPU 수 부족 또는 알 수 없음",
        "cantidad de CPU insuficiente o desconocida"
    ],
    "insufficient or unknown memory" => [
        "内存不足或未知",
        "記憶體不足或未知",
        "メモリ不足または容量不明",
        "메모리 부족 또는 알 수 없음",
        "memoria insuficiente o desconocida"
    ],
    "GPU not detected or vendor mismatch" => [
        "未检测到 GPU 或厂商不匹配",
        "未檢測到 GPU 或廠商不匹配",
        "GPU 未検出またはメーカー不一致",
        "GPU 미감지 또는 제조사 불일치",
        "GPU no detectada o fabricante incompatible"
    ],
    "required runtime not detected" => [
        "未检测到所需的运行环境",
        "未檢測到所需的執行環境",
        "必要な実行環境が見つかりません",
        "필수 런타임을 찾지 못함",
        "no se detectó el entorno requerido"
    ],
    "load unknown" => [
        "负载未知",
        "負載未知",
        "負荷不明",
        "부하 알 수 없음",
        "carga desconocida"
    ],
    "load above limit" => [
        "负载超出限制",
        "負載超出限制",
        "負荷が上限を超えています",
        "부하가 한도를 초과함",
        "carga superior al límite"
    ],
    "budget reserved for another ready stage" => [
        "预算已为其他就绪阶段预留",
        "預算已為其他就緒階段預留",
        "他の実行可能なステージ向けに予算を確保済み",
        "준비된 다른 단계에 예산이 예약됨",
        "presupuesto reservado para otra etapa lista"
    ],
    "waiting for dependencies" => [
        "正在等待依赖阶段",
        "正在等待依賴階段",
        "依存先の完了待ち",
        "선행 단계 대기 중",
        "esperando dependencias"
    ],
    "cancelled before dispatch" => [
        "提交前已取消",
        "提交前已取消",
        "割り当て前に中止",
        "배정 전 취소됨",
        "cancelado antes de asignar"
    ],
    "dependency did not succeed" => [
        "依赖阶段未成功",
        "依賴階段未成功",
        "依存先が正常に完了しませんでした",
        "선행 단계 실패",
        "falló una dependencia"
    ],
    "waiting for an eligible worker" => [
        "正在等待满足条件的工作节点",
        "正在等待滿足條件的工作節點",
        "条件を満たすワーカーを待機中",
        "조건에 맞는 워커 대기 중",
        "esperando un nodo apto"
    ],
    "no compatible authorized target" => [
        "无符合条件的已授权设备",
        "無符合條件的已授權裝置",
        "許可済みで条件に合う対象がありません",
        "호환되는 승인 대상 없음",
        "no hay destinos autorizados compatibles"
    ],
    "receipt verified" => [
        "回执已校验",
        "回執已驗證",
        "受領記録を検証済み",
        "수신 기록 검증됨",
        "comprobante verificado"
    ],
    "waiting for the worker receipt" => [
        "正在等待工作节点回执",
        "正在等待工作節點回執",
        "ワーカーの受領記録を待機中",
        "워커 수신 기록 대기 중",
        "esperando comprobante del nodo"
    ],

    // direct
    "unclosed quote in task command" => [
        "任务命令中的引号未闭合",
        "任務命令中的引號未閉合",
        "タスクコマンドの引用符が閉じていません",
        "작업 명령에 닫히지 않은 따옴표가 있습니다",
        "Comillas sin cerrar en la orden de tarea"
    ],
    "use /task @device MISSION GRANT ID [ARG ...]" => [
        "用法 /task @device MISSION GRANT ID [ARG ...]",
        "用法 /task @device MISSION GRANT ID [ARG ...]",
        "/task @device MISSION GRANT ID [ARG ...] を使用",
        "사용법 /task @device MISSION GRANT ID [ARG ...]",
        "Usa /task @device MISSION GRANT ID [ARG ...]"
    ],
    "use /cancel @device MISSION ID" => [
        "用法 /cancel @device MISSION ID",
        "用法 /cancel @device MISSION ID",
        "/cancel @device MISSION ID を使用",
        "사용법 /cancel @device MISSION ID",
        "Usa /cancel @device MISSION ID"
    ],
    "use /tasks [@device [MISSION [ID]]]" => [
        "用法 /tasks [@device [MISSION [ID]]]",
        "用法 /tasks [@device [MISSION [ID]]]",
        "/tasks [@device [MISSION [ID]]] を使用",
        "사용법 /tasks [@device [MISSION [ID]]]",
        "Usa /tasks [@device [MISSION [ID]]]"
    ],
    "Y Start task   Esc Cancel" => [
        "Y 启动任务   Esc 取消",
        "Y 啟動任務   Esc 取消",
        "Y タスク開始   Esc 中止",
        "Y 작업 시작   Esc 취소",
        "Y Iniciar tarea   Esc Cancelar"
    ],
    "Y Stop task   Esc Back" => [
        "Y 停止任务   Esc 返回",
        "Y 停止任務   Esc 返回",
        "Y タスク停止   Esc 戻る",
        "Y 작업 중지   Esc 뒤로",
        "Y Detener tarea   Esc Volver"
    ],
    "no matching grant for this controller, check /grants or use /request" => [
        "此控制端没有匹配的授权，请查看 /grants 或用 /request 申请",
        "此控制端沒有匹配的授權，請查看 /grants 或用 /request 申請",
        "このコントローラーに該当する許可がありません。/grants を確認するか /request で申請してください",
        "이 컨트롤러에 맞는 권한이 없습니다. /grants로 확인하거나 /request로 요청하세요",
        "Sin permiso compatible para este controlador. Consulta /grants o usa /request"
    ],
    "arguments outside the grant, check /grants" => [
        "参数超出授权范围，请查看 /grants",
        "參數超出授權範圍，請查看 /grants",
        "引数が許可範囲外です。/grants を確認してください",
        "인수가 허용 범위를 벗어났습니다. /grants를 확인하세요",
        "Argumentos fuera del permiso. Consulta /grants"
    ],
    "unlimited" => [
        "无限制",
        "無限制",
        "制限なし",
        "무제한",
        "sin límite"
    ],
    "all portable output names" => [
        "所有可移植输出文件名",
        "所有可移植輸出檔案名",
        "移植可能なすべての出力名",
        "이식 가능한 모든 출력 이름",
        "todos los nombres de salida portables"
    ],
    "Runs as the worker account without a sandbox. No model call." => [
        "使用工作节点账户执行，无沙箱。不调用模型。",
        "使用工作節點賬戶執行，無沙箱。不調用模型。",
        "ワーカーのアカウントでサンドボックスなしで実行します。モデル呼び出しはありません。",
        "워커 계정으로 샌드박스 없이 실행합니다. 모델 호출은 없습니다.",
        "Se ejecuta con la cuenta del nodo sin aislamiento. No se llama al modelo."
    ],
    "Start direct task?" => [
        "启动单个任务吗？",
        "啟動單個任務嗎？",
        "タスクを直接開始しますか？",
        "직접 작업을 시작할까요?",
        "¿Iniciar la tarea directa?"
    ],
    "Stop this direct task. Completed side effects remain." => [
        "停止此任务。已产生的更改会保留。",
        "停止此任務。已產生的更改會保留。",
        "この直接タスクを停止します。実行済みの変更は残ります。",
        "이 직접 작업을 중지합니다. 이미 적용된 변경 사항은 유지됩니다.",
        "Detiene la tarea directa. Los cambios ya realizados se conservan."
    ],
    "Cancel direct task?" => [
        "取消此任务吗？",
        "取消此任務嗎？",
        "直接タスクを中止しますか？",
        "직접 작업을 취소할까요?",
        "¿Cancelar la tarea directa?"
    ],
    "missing task list" => [
        "缺少任务列表",
        "缺少任務清單",
        "タスク一覧がありません",
        "작업 목록 없음",
        "Falta la lista de tareas"
    ],
    "No visible direct tasks. Use /grants to find an approved program." => [
        "没有可见任务。用 /grants 查找已授权程序。",
        "沒有可見任務。用 /grants 查找已授權程式。",
        "表示できる直接タスクはありません。/grants で許可済みのプログラムを探せます。",
        "표시할 직접 작업이 없습니다. /grants에서 승인된 프로그램을 찾으세요.",
        "No hay tareas directas visibles. Busca un programa autorizado en /grants."
    ],
    "More tasks" => [
        "更多任务",
        "更多任務",
        "他のタスク",
        "작업 더 보기",
        "Más tareas"
    ],
    "Open the next page" => [
        "打开下一页",
        "開啟下一頁",
        "次のページを開く",
        "다음 페이지 열기",
        "Abrir la página siguiente"
    ],
    "Results" => [
        "结果",
        "結果",
        "結果",
        "결과",
        "Resultados"
    ],
    "Last known state. Automatic refresh stopped." => [
        "上次记录的状态。自动刷新已停止。",
        "上次紀錄的狀態。自動重新整理已停止。",
        "最終確認時の状態です。自動更新は停止しました。",
        "마지막으로 확인한 상태입니다. 자동 새로고침이 중지되었습니다.",
        "Último estado conocido. Se detuvo la actualización automática."
    ],
    "Following this task in Mission Control." => [
        "正在控制面板中跟踪此任务。",
        "正在控制面板中跟蹤此任務。",
        "コントロールパネルでこのタスクを追跡中です。",
        "제어판에서 이 작업을 추적하고 있습니다.",
        "Seguimiento activo en el panel de control."
    ],

    // editor
    "Plan an experiment or rerun a workflow" => [
        "规划实验或重跑工作流",
        "規劃實驗或重跑工作流",
        "実験を計画、またはワークフローを再実行",
        "실험 계획 또는 워크플로 재실행",
        "Planificar un experimento o repetir un flujo"
    ],
    "Open a mission conversation or use off to leave" => [
        "打开项目对话，用 off 退出",
        "開啟專案對話，用 off 離開",
        "ミッションの会話を開く。off で終了",
        "미션 대화 열기, off로 나가기",
        "Abrir una conversación de misión o salir con off"
    ],
    "Switch mission chats and find pending plans" => [
        "切换对话，查看待审批计划",
        "切換對話，查看待審批計劃",
        "会話を切り替え、確認待ちの計画を探す",
        "미션 대화 전환 및 대기 중인 계획 찾기",
        "Cambiar de conversación y buscar planes pendientes"
    ],
    "Review a proposal in mission chat" => [
        "审阅当前对话中的计划",
        "審閱目前對話中的計劃",
        "会話内の提案を確認",
        "미션 대화에서 제안 검토",
        "Revisar una propuesta en la conversación"
    ],
    "Decline a pending chat proposal" => [
        "拒绝待审批的计划",
        "拒絕待審批的計劃",
        "会話の保留中の提案を却下",
        "대기 중인 대화 제안 거절",
        "Rechazar una propuesta pendiente"
    ],
    "Review a direct task on one device" => [
        "在单台设备上审阅任务",
        "在單台裝置上審閱任務",
        "1 台で実行する直接タスクを確認",
        "기기 하나의 직접 작업 검토",
        "Revisar una tarea directa en un dispositivo"
    ],
    "Inspect direct tasks and outputs" => [
        "查看单个任务及其输出",
        "查看單個任務及其輸出",
        "直接タスクと出力を確認",
        "직접 작업 및 출력 확인",
        "Ver tareas directas y salidas"
    ],
    "Results and pending approvals across missions" => [
        "查看各项目的结果和待审批申请",
        "查看各專案的結果和待審批申請",
        "全ミッションの結果と承認待ち項目",
        "모든 미션의 결과 및 승인 대기 항목",
        "Resultados y aprobaciones de todas las misiones"
    ],
    "Browse pipelines, matrices and tasks" => [
        "浏览流水线、实验矩阵和单个任务",
        "瀏覽流水線、實驗矩陣和單個任務",
        "パイプライン、行列、タスクを表示",
        "파이프라인, 매트릭스, 작업 보기",
        "Explorar flujos, matrices y tareas"
    ],
    "Review a graph, follow stages or read results" => [
        "审阅计划、跟踪各阶段、查看结果",
        "審閱計劃、跟蹤各階段、查看結果",
        "グラフを確認し、ステージや結果を表示",
        "그래프 검토, 단계 추적 및 결과 확인",
        "Revisar el grafo, seguir etapas o ver resultados"
    ],
    "Review cancellation of a direct task" => [
        "确认取消单个任务",
        "確認取消單個任務",
        "直接タスクの中止を確認",
        "직접 작업 취소 검토",
        "Revisar la cancelación de una tarea directa"
    ],
    "Connect an existing agent over stdio" => [
        "通过 stdio 接入已有 Agent",
        "通過 stdio 接入已有 Agent",
        "既存のエージェントを stdio で接続",
        "기존 에이전트를 stdio로 연결",
        "Conectar un agente existente por stdio"
    ],
    "Review a first CPU experiment with no model calls" => [
        "预览首个 CPU 实验，不调用模型",
        "預覽首個 CPU 實驗，不調用模型",
        "モデルを使わず最初の CPU 実験を確認",
        "모델 호출 없이 첫 CPU 실험 검토",
        "Revisar el primer experimento de CPU sin usar modelos"
    ],
    "Check device connections and available interpreters" => [
        "检查连接和可用的解释器",
        "檢查連線和可用的解釋器",
        "デバイスの接続と実行環境を確認",
        "기기 연결과 사용 가능한 인터프리터 확인",
        "Comprobar conexiones e intérpretes disponibles"
    ],
    "Draft a script and matrix for selected devices" => [
        "为所选设备起草脚本和实验矩阵",
        "為所選裝置起草指令碼和實驗矩陣",
        "選択デバイス向けのスクリプトと行列を作成",
        "선택한 기기의 스크립트와 매트릭스 초안 작성",
        "Preparar un script y una matriz para los dispositivos"
    ],
    "Share an existing script or draft for review" => [
        "分享本地脚本或草稿，供对方审阅",
        "分享本機指令碼或草稿，供對方審閱",
        "既存のスクリプトや下書きを確認用に共有",
        "검토할 기존 스크립트 또는 초안 공유",
        "Compartir un script o borrador para revisión"
    ],
    "Pending script requests for this device" => [
        "查看本机待审的脚本申请",
        "查看本機待審的指令碼申請",
        "このデバイスの承認待ちスクリプト",
        "이 기기의 대기 중인 스크립트 요청",
        "Solicitudes de scripts pendientes en este dispositivo"
    ],
    "Read a request and choose local permissions" => [
        "阅读申请，选择本地授权范围",
        "閱讀申請，選擇本機授權範圍",
        "依頼内容を読み、ローカル権限を選択",
        "요청을 읽고 로컬 권한 선택",
        "Leer una solicitud y elegir permisos locales"
    ],
    "Decline a pending script request" => [
        "拒绝待审的脚本申请",
        "拒絕待審的指令碼申請",
        "保留中のスクリプト申請を却下",
        "대기 중인 스크립트 요청 거절",
        "Rechazar una solicitud de script pendiente"
    ],
    "View recent deliveries" => [
        "查看最近发送的申请",
        "查看最近傳送的申請",
        "最近の送信状況を表示",
        "최근 전송 보기",
        "Ver envíos recientes"
    ],
    "Resume a delivery and check approvals" => [
        "继续检查之前提交的申请",
        "繼續檢查之前提交的申請",
        "送信を再開して承認を確認",
        "전송 재개 및 승인 확인",
        "Reanudar un envío y comprobar aprobaciones"
    ],
    "Toggle Mission Control" => [
        "切换控制面板",
        "切換控制面板",
        "コントロールパネルを切り替え",
        "제어판 전환",
        "Alternar el panel de control"
    ],
    "Preview a theme or save a default" => [
        "预览主题或保存为默认",
        "預覽主題或儲存為預設",
        "テーマをプレビュー、または既定値を保存",
        "테마 미리보기 또는 기본값 저장",
        "Previsualizar un tema o guardar uno predeterminado"
    ],
    "Interface language" => [
        "界面语言",
        "介面語言",
        "表示言語 / Language",
        "화면 언어 / Language",
        "Idioma / Language"
    ],
    "Switch runs or read a saved answer" => [
        "切换实验或查看已保存的回答",
        "切換實驗或查看已儲存的回答",
        "実行を切り替えるか保存済みの回答を読む",
        "실행 전환 또는 저장한 답변 읽기",
        "Cambiar de ejecución o leer una respuesta guardada"
    ],
    "Switch to a run or @mission" => [
        "切换到指定实验或 @mission",
        "切換到指定實驗或 @mission",
        "実行または @mission に切り替え",
        "실행 또는 @mission으로 전환",
        "Cambiar a una ejecución o @mission"
    ],
    "Read progress without inference" => [
        "查看进度，不调用模型",
        "查看進度，不調用模型",
        "モデルを呼び出さず進捗を確認",
        "모델 호출 없이 진행 상황 보기",
        "Consultar el progreso sin inferencia"
    ],
    "Read full answers and local notes" => [
        "阅读完整回答和本地笔记",
        "閱讀完整回答和本機筆記",
        "回答の全文とローカルメモを読む",
        "전체 답변 및 로컬 메모 읽기",
        "Leer respuestas completas y notas locales"
    ],
    "Save a private note on the current run" => [
        "为当前实验保存私密笔记",
        "為目前實驗儲存私密筆記",
        "この実行に非公開メモを保存",
        "현재 실행에 비공개 메모 저장",
        "Guardar una nota privada en la ejecución actual"
    ],
    "Ask with the last question and summary" => [
        "带上次问题和摘要追问",
        "帶上次問題和摘要追問",
        "直前の質問と要約を添えて質問",
        "이전 질문과 요약을 포함해 질문",
        "Preguntar con la última consulta y su resumen"
    ],
    "Verify results and compare measurements" => [
        "校验结果并比较测量数据",
        "驗證結果並比較測量資料",
        "結果を検証して測定値を比較",
        "결과 검증 및 측정값 비교",
        "Verificar resultados y comparar mediciones"
    ],
    "Hold new samples" => [
        "暂停调度新样本",
        "暫停調度新樣本",
        "新規サンプルを保留",
        "새 샘플 보류",
        "Pausar muestras nuevas"
    ],
    "Continue this experiment" => [
        "继续本次实验",
        "繼續本次實驗",
        "この実験を続行",
        "이 실험 계속",
        "Continuar este experimento"
    ],
    "Save current configuration as a workflow" => [
        "将当前配置保存为工作流",
        "將目前設定儲存為工作流",
        "現在の設定をワークフローとして保存",
        "현재 설정을 워크플로로 저장",
        "Guardar los ajustes actuales como flujo"
    ],
    "List saved workflows" => [
        "查看已保存的工作流",
        "查看已儲存的工作流",
        "保存済みのワークフローを表示",
        "저장된 워크플로 목록",
        "Ver flujos guardados"
    ],
    "Ask a question about verified results" => [
        "针对已校验的结果提问",
        "針對已驗證的結果提問",
        "検証済み結果について質問",
        "검증한 결과에 대해 질문",
        "Preguntar sobre resultados verificados"
    ],
    "Choose a local container or image" => [
        "选择本机容器或镜像",
        "選擇本機容器或映像檔",
        "ローカルのコンテナかイメージを選択",
        "로컬 컨테이너 또는 이미지 선택",
        "Elegir un contenedor o una imagen local"
    ],
    "Use a local OCI image in BoxLite" => [
        "在 BoxLite 中使用本地 OCI 镜像",
        "在 BoxLite 中使用本機 OCI 映像檔",
        "BoxLite でローカル OCI イメージを使用",
        "BoxLite에서 로컬 OCI 이미지 사용",
        "Usar una imagen OCI local en BoxLite"
    ],
    "Open a working directory" => [
        "打开工作目录",
        "開啟工作目錄",
        "作業ディレクトリを開く",
        "작업 디렉터리 열기",
        "Abrir un directorio de trabajo"
    ],
    "Choose read access for this directory" => [
        "设置此目录的只读访问权限",
        "設定此目錄的只讀訪問權限",
        "このディレクトリの読み取り権限を設定",
        "이 디렉터리의 읽기 권한 설정",
        "Elegir el acceso de lectura de este directorio"
    ],
    "Propose a matrix using existing grants" => [
        "用现有授权提议参数矩阵",
        "用現有授權提議參數矩陣",
        "既存の許可でパラメーター行列を提案",
        "기존 권한으로 매트릭스 제안",
        "Proponer una matriz con permisos existentes"
    ],
    "Choose or reset a model for a local agent" => [
        "选择或重置本机 Agent 的模型",
        "選擇或重設本機 Agent 的模型",
        "ローカルエージェントのモデルを選択・リセット",
        "로컬 에이전트 모델 선택 또는 초기화",
        "Elegir o restablecer el modelo de un agente local"
    ],
    "Choose the master agent" => [
        "选择主 Agent",
        "選擇主 Agent",
        "メインエージェントを選択",
        "주 에이전트 선택",
        "Elegir el agente principal"
    ],
    "Set up Codex or Claude Code, including Skill + MCP" => [
        "配置 Codex 或 Claude Code、Skill 和 MCP",
        "設定 Codex 或 Claude Code、Skill 和 MCP",
        "Codex または Claude Code と Skill・MCP を設定",
        "Codex 또는 Claude Code 및 Skill과 MCP 설정",
        "Configurar Codex o Claude Code con Skill y MCP"
    ],
    "Read Codex limits without inference" => [
        "查询 Codex 额度，不调用模型",
        "查詢 Codex 額度，不調用模型",
        "モデルを呼び出さず Codex の上限を確認",
        "모델 호출 없이 Codex 한도 확인",
        "Ver límites de Codex sin inferencia"
    ],
    "Observed quotas and token usage" => [
        "查看已知额度和 Token 用量",
        "查看已知額度和 Token 用量",
        "確認済みの利用枠とトークン使用量",
        "관측된 할당량 및 토큰 사용량",
        "Cuotas observadas y uso de tokens"
    ],
    "Request a one-run script grant" => [
        "申请脚本单次运行权限",
        "申請指令碼單次執行權限",
        "スクリプトの 1 回限りの実行許可を申請",
        "스크립트 1회 실행 권한 요청",
        "Solicitar permiso para ejecutar un script una vez"
    ],
    "Inspect a paired device, worker and access" => [
        "查看已配对设备、工作节点和权限",
        "查看已配對裝置、工作節點和權限",
        "ペアリング済みデバイス、ワーカー、権限を確認",
        "페어링된 기기, 워커 및 권한 확인",
        "Ver un dispositivo vinculado, su nodo y el acceso"
    ],
    "Devices, identity and pairing requests" => [
        "管理设备、身份和配对申请",
        "管理裝置、身份和配對申請",
        "デバイス、ID、ペアリング申請",
        "기기, ID 및 페어링 요청",
        "Dispositivos, identidad y solicitudes de vinculación"
    ],
    "Review a restart of the local background worker" => [
        "确认重启本机后台工作节点",
        "確認重新啟動本機後台工作節點",
        "ローカルのバックグラウンドワーカーの再起動を確認",
        "로컬 백그라운드 워커 재시작 검토",
        "Revisar el reinicio del nodo local en segundo plano"
    ],
    "Start local worker" => [
        "启动本机工作节点",
        "啟動本機工作節點",
        "ローカルワーカーを起動",
        "로컬 워커 시작",
        "Iniciar el nodo local"
    ],
    "Find nearby devices or copy an invitation" => [
        "查找附近设备或复制邀请",
        "查找附近裝置或複製邀請",
        "近くのデバイスを探すか招待をコピー",
        "근처 기기 찾기 또는 초대 복사",
        "Buscar dispositivos cercanos o copiar una invitación"
    ],
    "Paste an invitation" => [
        "粘贴配对邀请",
        "貼上配對邀請",
        "招待を貼り付け",
        "초대 붙여넣기",
        "Pegar una invitación"
    ],
    "Approve a pending device" => [
        "批准设备加入",
        "批准裝置加入",
        "待機中のデバイスを承認",
        "대기 중인 기기 승인",
        "Aprobar un dispositivo pendiente"
    ],
    "Decline a pending device" => [
        "拒绝设备加入",
        "拒絕裝置加入",
        "待機中のデバイスを拒否",
        "대기 중인 기기 거절",
        "Rechazar un dispositivo pendiente"
    ],
    "Verify a private address for a paired device" => [
        "为已配对设备验证私有地址",
        "為已配對裝置驗證私有位址",
        "ペアリング済みデバイスのプライベートアドレスを検証",
        "페어링된 기기의 사설 주소 검증",
        "Verificar la dirección privada de un dispositivo vinculado"
    ],
    "Give a paired device a short name" => [
        "设置设备的本地昵称",
        "設定裝置的本機暱稱",
        "ペアリング済みデバイスに短い名前を設定",
        "페어링된 기기에 짧은 이름 설정",
        "Asignar un nombre corto a un dispositivo vinculado"
    ],
    "List available programs on paired devices" => [
        "查看已配对设备上的可用程序",
        "查看已配對裝置上的可用程式",
        "ペアリング済みデバイスの利用可能なプログラムを表示",
        "페어링된 기기에서 사용 가능한 프로그램 표시",
        "Ver programas disponibles en dispositivos vinculados"
    ],
    "Review local drafts without calling a model" => [
        "审阅本地草稿，不调用模型",
        "審閱本機草稿，不調用模型",
        "モデルを呼び出さずローカルの下書きを確認",
        "모델 호출 없이 로컬 초안 검토",
        "Revisar borradores locales sin llamar al modelo"
    ],
    "Ask a local CLI for a script to review" => [
        "让本地 CLI 生成待审脚本",
        "讓本機 CLI 生成待審指令碼",
        "ローカル CLI に確認用スクリプトの作成を依頼",
        "로컬 CLI에 검토할 스크립트 요청",
        "Pedir un script a una CLI local para revisarlo"
    ],
    "Approve a local script for a controller" => [
        "为控制端授权本地脚本",
        "為控制端授權本機指令碼",
        "コントローラーにローカルスクリプトを許可",
        "컨트롤러에 로컬 스크립트 실행 허가",
        "Autorizar un script local para un controlador"
    ],
    "Revoke a script grant on this device" => [
        "撤销本机的脚本授权",
        "撤銷本機的指令碼授權",
        "このデバイスのスクリプト許可を取り消す",
        "이 기기의 스크립트 권한 철회",
        "Revocar un permiso de script en este dispositivo"
    ],
    "Browse verified files and download a copy" => [
        "查看已校验文件，下载副本",
        "查看已驗證檔案，下載副本",
        "検証済みファイルを表示してコピーをダウンロード",
        "검증된 파일을 보고 사본 다운로드",
        "Ver archivos verificados y descargar una copia"
    ],
    "Read local job output or --stderr" => [
        "阅读本机作业日志或 --stderr",
        "閱讀本機作業日誌或 --stderr",
        "ローカルジョブの出力か --stderr を表示",
        "로컬 작업 출력 또는 --stderr 보기",
        "Leer salida del trabajo local o --stderr"
    ],
    "Local processes and CPU time" => [
        "查看本机进程和 CPU 时间",
        "查看本機程式和 CPU 時間",
        "ローカルプロセスと CPU 時間",
        "로컬 프로세스 및 CPU 시간",
        "Procesos locales y tiempo de CPU"
    ],
    "Shortcuts and examples" => [
        "快捷键和示例",
        "快捷鍵和示例",
        "ショートカットと使用例",
        "단축키 및 예시",
        "Atajos y ejemplos"
    ],
    "Leave jobs running and close" => [
        "退出界面，保留后台作业",
        "離開介面，保留後台作業",
        "ジョブを続行したまま閉じる",
        "작업을 실행한 채 닫기",
        "Cerrar sin detener los trabajos"
    ],
    "Enter a custom ID · ← Back" => [
        "手动输入模型名 · ← 返回",
        "手動輸入模型名 · ← 返回",
        "ID を手入力 · ← 戻る",
        "ID 직접 입력 · ← 뒤로",
        "Escribir ID · ← Volver"
    ],
    "Paste one command at a time. Nothing was submitted." => [
        "请一次粘贴一条命令。未提交任何内容。",
        "請一次貼上一條命令。未提交任何內容。",
        "コマンドは 1 件ずつ貼り付けてください。送信していません。",
        "명령은 한 번에 하나씩 붙여넣으세요. 전송한 내용이 없습니다.",
        "Pega una orden a la vez. No se envió nada."
    ],
    "Paste too long. Input unchanged." => [
        "粘贴内容太长。已保留原输入。",
        "貼上內容太長。已保留原輸入。",
        "貼り付ける内容が長すぎます。入力は変更していません。",
        "붙여넣을 내용이 너무 깁니다. 입력을 유지했습니다.",
        "Texto demasiado largo. Se conserva tu entrada."
    ],

    // files
    "invalid output receipt" => [
        "输出文件回执无效",
        "輸出檔案回執無效",
        "出力の受領記録が無効です",
        "출력 수신 기록이 올바르지 않습니다",
        "Comprobante de salida no válido"
    ],
    "result no longer matches this receipt" => [
        "结果与此回执不再匹配",
        "結果與此回執不再匹配",
        "結果がこの受領記録と一致しません",
        "결과가 이 수신 기록과 일치하지 않습니다",
        "El resultado ya no coincide con este comprobante"
    ],
    "SUNDANCER_DOWNLOADS must be an absolute directory" => [
        "SUNDANCER_DOWNLOADS 必须为绝对目录",
        "SUNDANCER_DOWNLOADS 必須為絕對目錄",
        "SUNDANCER_DOWNLOADS にはディレクトリの絶対パスが必要です",
        "SUNDANCER_DOWNLOADS는 절대 디렉터리 경로여야 합니다",
        "SUNDANCER_DOWNLOADS requiere la ruta absoluta de un directorio"
    ],
    "choose a printable download path" => [
        "请选择不含控制字符的下载路径",
        "請選擇不含控制字元的下載路徑",
        "表示可能な文字のダウンロード先を選んでください",
        "출력 가능한 문자로 된 다운로드 경로를 선택하세요",
        "Elige una ruta de descarga con caracteres imprimibles"
    ],
    "Download this result?" => [
        "下载此结果吗？",
        "下載此結果嗎？",
        "この結果をダウンロードしますか？",
        "이 결과를 다운로드할까요?",
        "¿Descargar este resultado?"
    ],
    "Verify the bytes before saving. Existing files will not be overwritten." => [
        "保存前会校验文件内容。不会覆盖已有文件。",
        "儲存前會驗證檔案內容。不會覆蓋已有檔案。",
        "保存前に内容を検証します。既存ファイルは上書きしません。",
        "저장 전에 바이트를 검증합니다. 기존 파일은 덮어쓰지 않습니다.",
        "Se verifican los datos antes de guardar. No se sobrescriben archivos existentes."
    ],
    "output already exists or is inaccessible; choose another SUNDANCER_DOWNLOADS directory" => [
        "文件已存在或不可访问，请更换 SUNDANCER_DOWNLOADS 目录",
        "檔案已存在或不可訪問，請更換 SUNDANCER_DOWNLOADS 目錄",
        "出力が既に存在するかアクセスできません。別の SUNDANCER_DOWNLOADS を指定してください",
        "출력이 이미 있거나 접근할 수 없습니다. 다른 SUNDANCER_DOWNLOADS 디렉터리를 선택하세요",
        "La salida existe o no es accesible. Elige otro directorio en SUNDANCER_DOWNLOADS"
    ],
    "Download verified" => [
        "下载已校验",
        "下載已驗證",
        "ダウンロードを検証しました",
        "다운로드 검증 완료",
        "Descarga verificada"
    ],
    "Showing the first 200 records. Download for all rows." => [
        "仅显示前 200 条记录。可下载完整文件。",
        "僅顯示前 200 條紀錄。可下載完整檔案。",
        "先頭 200 件を表示中です。全行はダウンロードしてください。",
        "처음 200개 레코드를 표시합니다. 전체 행은 다운로드하세요.",
        "Se muestran los primeros 200 registros. Descarga para ver todas las filas."
    ],
    "D Download   Esc Close" => [
        "D 下载   Esc 关闭",
        "D 下載   Esc 關閉",
        "D ダウンロード   Esc 閉じる",
        "D 다운로드   Esc 닫기",
        "D Descargar   Esc Cerrar"
    ],
    "Raw text" => [
        "原文",
        "原文",
        "生テキスト",
        "원본 텍스트",
        "Texto original"
    ],
    "Table" => [
        "表格",
        "表格",
        "表",
        "표",
        "Tabla"
    ],
    "Text" => [
        "文本",
        "文字",
        "テキスト",
        "텍스트",
        "Texto"
    ],
    "Showing first 1000 lines. Download for the full file." => [
        "仅显示前 1000 行。可下载完整文件。",
        "僅顯示前 1000 行。可下載完整檔案。",
        "先頭 1000 行を表示中です。全文はダウンロードしてください。",
        "처음 1000줄을 표시합니다. 전체 파일은 다운로드하세요.",
        "Se muestran las primeras 1000 líneas. Descarga el archivo para verlo completo."
    ],
    "D Save   V Raw   ←→   Esc" => [
        "D 保存   V 原文   ←→   Esc",
        "D 儲存   V 原文   ←→   Esc",
        "D 保存   V 原文   ←→   Esc",
        "D 저장   V 원본   ←→   Esc",
        "D Guardar   V Original   ←→   Esc"
    ],
    "V Formatted   D Download   Esc Close" => [
        "V 格式化   D 下载   Esc 关闭",
        "V 格式化   D 下載   Esc 關閉",
        "V 整形   D ダウンロード   Esc 閉じる",
        "V 서식   D 다운로드   Esc 닫기",
        "V Formato   D Descargar   Esc Cerrar"
    ],
    "←→ Columns   V Raw   D Download   Esc Close" => [
        "←→ 切换列   V 原文   D 下载   Esc 关闭",
        "←→ 切換列   V 原文   D 下載   Esc 關閉",
        "←→ 列   V 原文   D ダウンロード   Esc 閉じる",
        "←→ 열   V 원본   D 다운로드   Esc 닫기",
        "←→ Columnas   V Original   D Descargar   Esc Cerrar"
    ],
    "V Raw   D Download   ↑↓ Scroll   Esc Close" => [
        "V 原文   D 下载   ↑↓ 滚动   Esc 关闭",
        "V 原文   D 下載   ↑↓ 滾動   Esc 關閉",
        "V 原文   D ダウンロード   ↑↓ スクロール   Esc 閉じる",
        "V 원본   D 다운로드   ↑↓ 스크롤   Esc 닫기",
        "V Original   D Descargar   ↑↓ Desplazar   Esc Cerrar"
    ],
    "No results collected yet." => [
        "暂未收集到结果。",
        "暫未收集到結果。",
        "まだ結果はありません。",
        "아직 수집된 결과가 없습니다.",
        "Aún no hay resultados."
    ],
    "Results   /   select to preview" => [
        "结果   /   选择文件预览",
        "結果   /   選擇檔案預覽",
        "結果   /   選択してプレビュー",
        "결과   /   선택하여 미리보기",
        "Resultados   /   elige para previsualizar"
    ],
    "More results" => [
        "更多结果",
        "更多結果",
        "他の結果",
        "결과 더 보기",
        "Más resultados"
    ],
    "See the next 50 files" => [
        "查看下 50 个文件",
        "查看下 50 個檔案",
        "次の 50 ファイルを表示",
        "다음 파일 50개 보기",
        "Ver los 50 archivos siguientes"
    ],
    "no direct task selected" => [
        "尚未选择任务",
        "尚未選擇任務",
        "直接タスクが未選択です",
        "선택한 직접 작업이 없습니다",
        "No hay tarea directa seleccionada"
    ],
    "not a collected pipeline output" => [
        "未收集到该流水线输出",
        "未收集到該流水線輸出",
        "収集済みのパイプライン出力ではありません",
        "수집된 파이프라인 출력이 아닙니다",
        "La salida no se recogió en el flujo"
    ],
    "missing pipeline" => [
        "缺少流水线",
        "缺少流水線",
        "パイプラインがありません",
        "파이프라인 없음",
        "Falta el flujo"
    ],
    "missing stage" => [
        "缺少阶段",
        "缺少階段",
        "ステージがありません",
        "단계 없음",
        "Falta la etapa"
    ],
    "missing file" => [
        "缺少文件",
        "缺少檔案",
        "ファイルがありません",
        "파일 없음",
        "Falta el archivo"
    ],
    "missing digest" => [
        "缺少摘要",
        "缺少摘要",
        "ハッシュがありません",
        "해시 없음",
        "Falta el hash"
    ],
    "missing file size" => [
        "缺少文件大小",
        "缺少檔案大小",
        "ファイルサイズがありません",
        "파일 크기 없음",
        "Falta el tamaño del archivo"
    ],
    "use /results ID, /results run ID or /results task" => [
        "用法 /results ID、/results run ID 或 /results task",
        "用法 /results ID、/results run ID 或 /results task",
        "/results ID、/results run ID または /results task を使用",
        "/results ID, /results run ID 또는 /results task 사용",
        "Usa /results ID, /results run ID o /results task"
    ],
    "use /logs JOB [--stderr], see /jobs" => [
        "用法 /logs JOB [--stderr]，可在 /jobs 中查看作业",
        "用法 /logs JOB [--stderr]，可在 /jobs 中查看作業",
        "/logs JOB [--stderr] を使用。/jobs を参照",
        "/logs JOB [--stderr] 사용. /jobs 참조",
        "Usa /logs JOB [--stderr]. Consulta /jobs"
    ],

    // grants
    "expired" => [
        "已过期",
        "已過期",
        "期限切れ",
        "만료됨",
        "caducado"
    ],
    "No programs available. Use /request @device or approve a script on the worker with /grant." => [
        "暂无可用程序。请用 /request @device 申请，或在工作节点用 /grant 授权。",
        "暫無可用程式。請用 /request @device 申請，或在工作節點用 /grant 授權。",
        "利用できるプログラムがありません。/request @device で依頼するか、ワーカーで /grant を使ってスクリプトを許可してください。",
        "사용 가능한 프로그램이 없습니다. /request @device로 요청하거나 워커에서 /grant로 스크립트를 승인하세요.",
        "No hay programas disponibles. Usa /request @device o autoriza un script con /grant en el nodo."
    ],
    "Approved programs" => [
        "已授权程序",
        "已授權程式",
        "許可済みのプログラム",
        "승인된 프로그램",
        "Programas autorizados"
    ],
    "exhausted" => [
        "已用完",
        "已用完",
        "回数切れ",
        "소진됨",
        "agotado"
    ],
    "1 attempt" => [
        "剩余 1 次",
        "剩餘 1 次",
        "試行 1 回",
        "시도 1회",
        "1 intento"
    ],
    "Other devices" => [
        "其他设备",
        "其他裝置",
        "他のデバイス",
        "다른 기기",
        "Otros dispositivos"
    ],
    "Check unavailable or unapproved devices" => [
        "检查无法连接或未授权的设备",
        "檢查無法連線或未授權的裝置",
        "利用不可または未承認のデバイスを確認",
        "사용할 수 없거나 미승인된 기기 확인",
        "Revisar dispositivos no disponibles o sin autorizar"
    ],
    "Details" => [
        "详情",
        "詳情",
        "詳細",
        "세부 정보",
        "Detalles"
    ],
    "none" => [
        "无",
        "無",
        "なし",
        "없음",
        "ninguno"
    ],
    " or " => [
        " 或 ",
        " 或 ",
        " または ",
        " 또는 ",
        " o "
    ],
    "No attempts left" => [
        "次数已用完",
        "次數已用完",
        "残り試行回数なし",
        "남은 시도 없음",
        "Sin intentos disponibles"
    ],
    "1 attempt total" => [
        "共可尝试 1 次",
        "共可嘗試 1 次",
        "合計 1 回",
        "총 1회",
        "1 intento en total"
    ],
    "uncapped attempts" => [
        "不限制尝试次数",
        "不限制嘗試次數",
        "試行回数の制限なし",
        "시도 횟수 무제한",
        "intentos sin límite"
    ],
    "all eligible files" => [
        "所有符合条件的文件",
        "所有符合條件的檔案",
        "対象ファイルすべて",
        "해당하는 모든 파일",
        "todos los archivos permitidos"
    ],
    "No new attempts. Press A to request a new grant or L to inspect previous tasks." => [
        "没有剩余尝试次数。按 A 重新申请授权，或按 L 查看历史任务。",
        "沒有剩餘嘗試次數。按 A 重新申請授權，或按 L 查看歷史任務。",
        "新規試行はできません。A で再申請、L で以前のタスクを確認できます。",
        "새로 시도할 수 없습니다. A로 권한을 다시 요청하거나 L로 이전 작업을 확인하세요.",
        "No quedan intentos nuevos. Pulsa A para pedir permiso o L para ver tareas anteriores."
    ],
    "T fills an editable command. Review it separately before starting." => [
        "T 填入可编辑的命令。启动前需另行审阅。",
        "T 填入可編輯的命令。啟動前需另行審閱。",
        "T で編集可能なコマンドを入力します。開始前に改めて確認してください。",
        "T로 편집 가능한 명령을 채웁니다. 시작하기 전에 별도로 검토하세요.",
        "T rellena una orden editable. Revísala por separado antes de iniciar."
    ],
    "device name changed, reopen /grants" => [
        "设备名称已变更，请重新打开 /grants",
        "裝置名稱已變更，請重新開啟 /grants",
        "デバイス名が変わりました。/grants を開き直してください",
        "기기 이름이 변경되었습니다. /grants를 다시 여세요",
        "Cambió el nombre del dispositivo. Vuelve a abrir /grants"
    ],
    "No new attempts available. Check /grants." => [
        "没有剩余尝试次数。请查看 /grants。",
        "沒有剩餘嘗試次數。請查看 /grants。",
        "新規試行はできません。/grants を確認してください。",
        "새로 시도할 수 없습니다. /grants를 확인하세요.",
        "No quedan intentos nuevos. Consulta /grants."
    ],
    "invalid program identifier" => [
        "程序标识无效",
        "程式標識無效",
        "プログラム ID が無効です",
        "잘못된 프로그램 ID입니다",
        "ID de programa no válido"
    ],
    "argument cannot be displayed safely" => [
        "无法安全显示此参数",
        "無法安全顯示此參數",
        "引数を安全に表示できません",
        "인수를 안전하게 표시할 수 없습니다",
        "El argumento no se puede mostrar de forma segura"
    ],
    "Enter to review the task. Nothing has started." => [
        "按 Enter 审阅任务。尚未启动。",
        "按 Enter 審閱任務。尚未啟動。",
        "Enter でタスクを確認します。まだ開始していません。",
        "Enter로 작업을 검토하세요. 아직 시작되지 않았습니다.",
        "Pulsa Enter para revisar la tarea. No se ha iniciado nada."
    ],
    "unclosed quote in /grant" => [
        "/grant 中的引号未闭合",
        "/grant 中的引號未閉合",
        "/grant の引用符が閉じていません",
        "/grant에 닫히지 않은 따옴표가 있습니다",
        "Comillas sin cerrar en /grant"
    ],
    "direct execution" => [
        "直接执行",
        "直接執行",
        "直接実行",
        "직접 실행",
        "ejecución directa"
    ],
    "all eligible top-level output files" => [
        "所有符合条件的顶层输出文件",
        "所有符合條件的頂層輸出檔案",
        "出力の最上位にある対象ファイルすべて",
        "최상위의 해당 출력 파일 모두",
        "todos los archivos de salida permitidos del nivel superior"
    ],
    "Arguments   none" => [
        "参数   无",
        "參數   無",
        "引数   なし",
        "인수   없음",
        "Argumentos   ninguno"
    ],
    "Trust the script and its interpreter before approving. This grants no model calls." => [
        "仅在信任脚本及解释器时批准。此授权不包含模型调用。",
        "僅在信任指令碼及解釋器時批准。此授權不包含模型調用。",
        "スクリプトと実行環境を信頼できる場合のみ許可してください。モデル呼び出しは許可されません。",
        "스크립트와 인터프리터를 신뢰할 때만 승인하세요. 모델 호출 권한은 부여되지 않습니다.",
        "Confirma que confías en el script y su intérprete. Este permiso no autoriza llamadas al modelo."
    ],
    "Allow a script on this device?" => [
        "允许在此设备上运行脚本吗？",
        "允許在此裝置上執行指令碼嗎？",
        "このデバイスでスクリプトを許可しますか？",
        "이 기기에서 스크립트를 허용할까요?",
        "¿Autorizar un script en este dispositivo?"
    ],
    "Grants on this device" => [
        "本机授出的权限",
        "本機授出的權限",
        "このデバイスの許可",
        "이 기기의 권한",
        "Permisos en este dispositivo"
    ],
    "No grants issued yet. Review a script with /grant." => [
        "尚未授出权限。用 /grant 审阅脚本。",
        "尚未授出權限。用 /grant 審閱指令碼。",
        "まだ許可はありません。/grant でスクリプトを確認できます。",
        "아직 부여한 권한이 없습니다. /grant로 스크립트를 검토하세요.",
        "Aún no se concedieron permisos. Revisa un script con /grant."
    ],
    "left fleet" => [
        "已离开设备组",
        "已離開裝置組",
        "グループを離脱",
        "그룹 탈퇴",
        "salió del grupo"
    ],
    "Local grant" => [
        "本机授权",
        "本機授權",
        "ローカルの許可",
        "로컬 권한",
        "Permiso local"
    ],
    "use /grants here to find the grant id" => [
        "用 /grants here 查找授权 ID",
        "用 /grants here 查找授權 ID",
        "/grants here で許可 ID を確認してください",
        "/grants here로 권한 ID를 확인하세요",
        "Busca el ID del permiso con /grants here"
    ],
    "grant already revoked" => [
        "该授权已撤销",
        "該授權已撤銷",
        "許可は既に取り消されています",
        "이미 철회한 권한입니다",
        "El permiso ya se revocó"
    ],
    "Further submissions and downloads stop. Running processes continue." => [
        "撤销后不再接受新提交或下载。已启动的进程会继续运行。",
        "撤銷後不再接受新提交或下載。已啟動的程式會繼續執行。",
        "今後の送信とダウンロードを停止します。実行中のプロセスは続行します。",
        "추가 제출과 다운로드를 중지합니다. 실행 중인 프로세스는 계속됩니다.",
        "Se bloquean nuevos envíos y descargas. Los procesos activos continúan."
    ],
    "Revoke this script grant?" => [
        "撤销此脚本授权吗？",
        "撤銷此指令碼授權嗎？",
        "このスクリプトの許可を取り消しますか？",
        "이 스크립트 권한을 철회할까요?",
        "¿Revocar el permiso de este script?"
    ],

    // language
    "Auto / System language" => [
        "自动 / 跟随系统",
        "自動 / 跟隨系統",
        "自動 / システム言語",
        "자동 / 시스템 언어",
        "Auto / Idioma del sistema"
    ],
    "Language preference must be a regular file." => [
        "语言偏好设置必须是普通文件。",
        "語言偏好設定必須是普通檔案。",
        "言語設定は通常のファイルである必要があります。",
        "언어 설정은 일반 파일이어야 합니다.",
        "La preferencia de idioma debe ser un archivo normal."
    ],
    "awaiting approval" => [
        "等待批准",
        "等待批准",
        "承認待ち",
        "승인 대기",
        "pendiente de aprobación"
    ],
    "script review" => [
        "待审脚本",
        "待審指令碼",
        "スクリプト確認",
        "스크립트 검토",
        "revisión de script"
    ],
    "active" => [
        "活动中",
        "活動中",
        "アクティブ",
        "활성",
        "activo"
    ],
    "pending" => [
        "待处理",
        "待處理",
        "保留中",
        "보류 중",
        "pendiente"
    ],
    "running" => [
        "运行中",
        "執行中",
        "実行中",
        "실행 중",
        "en curso"
    ],
    "waiting" => [
        "等待中",
        "等待中",
        "待機中",
        "대기 중",
        "en espera"
    ],
    "succeeded" => [
        "已完成",
        "已完成",
        "成功",
        "성공",
        "completado"
    ],
    "completed" => [
        "已完成",
        "已完成",
        "完了",
        "완료",
        "completado"
    ],
    "failed" => [
        "失败",
        "失敗",
        "失敗",
        "실패",
        "fallido"
    ],
    "cancelled" => [
        "已取消",
        "已取消",
        "中止済み",
        "취소됨",
        "cancelado"
    ],
    "cancelling" => [
        "取消中",
        "取消中",
        "中止中",
        "취소 중",
        "cancelando"
    ],
    "blocked" => [
        "受阻",
        "受阻",
        "ブロック中",
        "차단됨",
        "bloqueado"
    ],
    "revoked" => [
        "已撤销",
        "已撤銷",
        "取消済み",
        "철회됨",
        "revocado"
    ],
    "queued" => [
        "排队中",
        "排隊中",
        "キュー待ち",
        "대기열 등록됨",
        "en cola"
    ],
    "starting" => [
        "启动中",
        "啟動中",
        "起動中",
        "시작 중",
        "iniciando"
    ],
    "skipped" => [
        "已跳过",
        "已跳過",
        "スキップ済み",
        "건너뜀",
        "omitido"
    ],
    "paused" => [
        "已暂停",
        "已暫停",
        "一時停止中",
        "일시 중지됨",
        "en pausa"
    ],
    "offline" => [
        "离线",
        "離線",
        "オフライン",
        "오프라인",
        "sin conexión"
    ],
    "unavailable" => [
        "不可用",
        "不可用",
        "利用不可",
        "사용 불가",
        "no disponible"
    ],
    "unknown" => [
        "未知",
        "未知",
        "不明",
        "알 수 없음",
        "desconocido"
    ],
    "available" => [
        "可用",
        "可用",
        "利用可能",
        "사용 가능",
        "disponible"
    ],
    "declined" => [
        "已拒绝",
        "已拒絕",
        "却下済み",
        "거절됨",
        "rechazado"
    ],
    "approved" => [
        "已批准",
        "已批准",
        "承認済み",
        "승인됨",
        "aprobado"
    ],
    "denied" => [
        "未获授权",
        "未獲授權",
        "権限なし",
        "거부됨",
        "denegado"
    ],
    "stopped" => [
        "已停止",
        "已停止",
        "停止中",
        "중지됨",
        "detenido"
    ],

    // mod
    "Chat" => [
        "对话",
        "對話",
        "会話",
        "대화",
        "Chat"
    ],
    "Plan" => [
        "计划",
        "計劃",
        "計画",
        "계획",
        "Plan"
    ],
    "Analyze results" => [
        "分析结果",
        "分析結果",
        "結果を分析",
        "결과 분석",
        "Analizar resultados"
    ],
    "Follow up" => [
        "追问",
        "追問",
        "追加質問",
        "후속 질문",
        "Seguimiento"
    ],
    "reset unknown" => [
        "重置时间未知",
        "重設時間未知",
        "リセット時刻不明",
        "초기화 시간 알 수 없음",
        "reinicio desconocido"
    ],
    "Token totals exclude missing reports. Cost is unknown." => [
        "Token 总数未计入缺失报告。成本未知。",
        "Token 總數未計入缺失報告。成本未知。",
        "未報告分は総トークン数に含みません。費用は不明です。",
        "보고되지 않은 사용량은 토큰 합계에서 제외됩니다. 비용은 알 수 없습니다.",
        "El total de tokens excluye informes ausentes. Se desconoce el coste."
    ],
    "Request closed. Use /fleet to review the remaining requests." => [
        "申请已关闭。请用 /fleet 审阅剩余申请。",
        "申請已關閉。請用 /fleet 審閱剩餘申請。",
        "申請を閉じました。残りは /fleet で確認できます。",
        "요청을 닫았습니다. /fleet에서 남은 요청을 검토하세요.",
        "Solicitud cerrada. Revisa las demás en /fleet."
    ],
    "Approved. Device paired. No execution rights granted." => [
        "已批准并完成配对。未授予执行权限。",
        "已批准並完成配對。未授予執行權限。",
        "承認してペアリングしました。実行権限は付与していません。",
        "승인하여 기기를 페어링했습니다. 실행 권한은 부여되지 않았습니다.",
        "Dispositivo aprobado y vinculado. No se concedieron permisos de ejecución."
    ],
    "Invitation closed. Check membership in /fleet." => [
        "邀请已关闭。请在 /fleet 中检查成员。",
        "邀請已關閉。請在 /fleet 中檢查成員。",
        "招待を閉じました。/fleet でメンバーを確認してください。",
        "초대를 닫았습니다. /fleet에서 구성원을 확인하세요.",
        "Invitación cerrada. Comprueba los miembros en /fleet."
    ],
    "Device · this machine" => [
        "设备 · 本机",
        "裝置 · 本機",
        "デバイス · この端末",
        "기기 · 이 컴퓨터",
        "Dispositivo · este equipo"
    ],
    "Device · paired" => [
        "设备 · 已配对",
        "裝置 · 已配對",
        "デバイス · ペアリング済み",
        "기기 · 페어링됨",
        "Dispositivo · vinculado"
    ],
    "All paired devices and this machine" => [
        "本机和所有已配对的设备",
        "本機和所有已配對的裝置",
        "この端末とペアリング済みの全デバイス",
        "이 컴퓨터 및 페어링된 모든 기기",
        "Este equipo y todos los dispositivos vinculados"
    ],
    "Remote CLI · needs a grant for this decision" => [
        "远程 CLI · 需要针对此操作的授权",
        "遠端 CLI · 需要針對此操作的授權",
        "リモート CLI · この判断用の許可が必要",
        "원격 CLI · 이 결정에 대한 권한 필요",
        "CLI remota · requiere permiso para esta decisión"
    ],
    "no experiment yet, try /run" => [
        "尚无实验，请尝试 /run",
        "尚無實驗，請嘗試 /run",
        "実験がありません。/run を試してください",
        "실험이 없습니다. /run을 사용하세요",
        "Aún no hay experimentos. Prueba /run"
    ],
    "Last recorded progress   ·   0 model calls" => [
        "上次记录的进度   ·   不调用模型",
        "上次紀錄的進度   ·   不調用模型",
        "最後に記録した進捗   ·   モデル呼び出し 0 回",
        "마지막 진행 기록   ·   모델 호출 0회",
        "Último progreso registrado   ·   0 llamadas al modelo"
    ],
    "Verifying file…" => [
        "正在校验文件…",
        "正在驗證檔案…",
        "ファイルを検証中…",
        "파일 검증 중…",
        "Verificando archivo…"
    ],
    "Downloading and verifying…" => [
        "正在下载并校验…",
        "正在下載並驗證…",
        "ダウンロードして検証中…",
        "다운로드 및 검증 중…",
        "Descargando y verificando…"
    ],
    "Checking worker, programs and recent tasks…" => [
        "正在检查工作节点、程序和最近任务…",
        "正在檢查工作節點、程式和最近任務…",
        "ワーカー、プログラム、最近のタスクを確認中…",
        "워커, 프로그램 및 최근 작업 확인 중…",
        "Comprobando nodo, programas y tareas recientes…"
    ],
    "Contacting task worker…" => [
        "正在联系任务所在的工作节点…",
        "正在聯繫任務所在的工作節點…",
        "タスクのワーカーに接続中…",
        "작업 워커에 연결 중…",
        "Contactando con el nodo de la tarea…"
    ],
    "Planning with Pilot…" => [
        "正在使用 Pilot 规划…",
        "正在使用 Pilot 規劃…",
        "Pilot で計画中…",
        "Pilot으로 계획 작성 중…",
        "Planificando con Pilot…"
    ],
    "Opening local drafts…" => [
        "正在打开本地草稿…",
        "正在開啟本機草稿…",
        "ローカルの下書きを開いています…",
        "로컬 초안 여는 중…",
        "Abriendo borradores locales…"
    ],
    "Drafting a local script for review…" => [
        "正在起草本地脚本，稍后请审阅…",
        "正在起草本機指令碼，稍後請審閱…",
        "確認用のローカルスクリプトを作成中…",
        "검토할 로컬 스크립트 작성 중…",
        "Preparando un script local para revisar…"
    ],
    "Analysing verified results…" => [
        "正在分析已校验的结果…",
        "正在分析已驗證的結果…",
        "検証済みの結果を分析中…",
        "검증한 결과 분석 중…",
        "Analizando resultados verificados…"
    ],
    "Checking the current worker…" => [
        "正在检查当前工作节点…",
        "正在檢查目前工作節點…",
        "現在のワーカーを確認中…",
        "현재 워커 확인 중…",
        "Comprobando el nodo actual…"
    ],
    "Restarting the local worker…" => [
        "正在重启本机工作节点…",
        "正在重新啟動本機工作節點…",
        "ローカルワーカーを再起動中…",
        "로컬 워커 다시 시작 중…",
        "Reiniciando el nodo local…"
    ],
    "Checking local node…" => [
        "正在检查本机节点…",
        "正在檢查本機節點…",
        "ローカルノードを確認中…",
        "로컬 노드 확인 중…",
        "Comprobando el nodo local…"
    ],
    "Copying invitation…" => [
        "正在复制邀请…",
        "正在複製邀請…",
        "招待をコピー中…",
        "초대 복사 중…",
        "Copiando invitación…"
    ],
    "Checking the private address…" => [
        "正在检查私有地址…",
        "正在檢查私有位址…",
        "プライベートアドレスを確認中…",
        "사설 주소 확인 중…",
        "Comprobando la dirección privada…"
    ],
    "Checking devices and grants…" => [
        "正在检查设备和授权…",
        "正在檢查裝置和授權…",
        "デバイスと許可を確認中…",
        "기기 및 권한 확인 중…",
        "Comprobando dispositivos y permisos…"
    ],
    "Checking BoxLite…" => [
        "正在检查 BoxLite…",
        "正在檢查 BoxLite…",
        "BoxLite を確認中…",
        "BoxLite 확인 중…",
        "Comprobando BoxLite…"
    ],
    "Checking Docker…" => [
        "正在检查 Docker…",
        "正在檢查 Docker…",
        "Docker を確認中…",
        "Docker 확인 중…",
        "Comprobando Docker…"
    ],
    "Checking the local script…" => [
        "正在检查本地脚本…",
        "正在檢查本機指令碼…",
        "ローカルスクリプトを確認中…",
        "로컬 스크립트 확인 중…",
        "Comprobando el script local…"
    ],
    "Saving local permissions…" => [
        "正在保存本机权限…",
        "正在儲存本機權限…",
        "ローカル権限を保存中…",
        "로컬 권한 저장 중…",
        "Guardando permisos locales…"
    ],
    "Reading Codex limits…" => [
        "正在读取 Codex 额度…",
        "正在讀取 Codex 額度…",
        "Codex の利用上限を取得中…",
        "Codex 한도 읽는 중…",
        "Leyendo los límites de Codex…"
    ],
    "Verifying result files…" => [
        "正在校验结果文件…",
        "正在驗證結果檔案…",
        "結果ファイルを検証中…",
        "결과 파일 검증 중…",
        "Verificando archivos de resultados…"
    ],
    "Starting background controller…" => [
        "正在启动后台控制端…",
        "正在啟動後台控制端…",
        "バックグラウンドコントローラーを起動中…",
        "백그라운드 컨트롤러 시작 중…",
        "Iniciando el controlador en segundo plano…"
    ],
    "background request stopped" => [
        "后台请求已停止",
        "後台請求已停止",
        "バックグラウンドのリクエストが停止しました",
        "백그라운드 요청이 중지되었습니다",
        "Solicitud en segundo plano detenida"
    ],
    "Choose one model per agent" => [
        "每个 Agent 请选择一个模型",
        "每個 Agent 請選擇一個模型",
        "エージェントごとにモデルを 1 つ選んでください",
        "에이전트마다 모델을 하나만 선택하세요",
        "Elige un modelo por agente"
    ],
    "use @device/claude or @device/codex" => [
        "请用 @device/claude 或 @device/codex",
        "請用 @device/claude 或 @device/codex",
        "@device/claude または @device/codex を使用",
        "@device/claude 또는 @device/codex 사용",
        "Usa @device/claude o @device/codex"
    ],
    "enter a question or experiment goal" => [
        "请输入问题或实验目标",
        "請輸入問題或實驗目標",
        "質問か実験の目標を入力してください",
        "질문이나 실험 목표를 입력하세요",
        "Escribe una pregunta o el objetivo del experimento"
    ],
    "choose up to 8 agents" => [
        "最多选择 8 个 Agent",
        "最多選擇 8 個 Agent",
        "エージェントは最大 8 つまで選べます",
        "에이전트를 최대 8개까지 선택하세요",
        "Elige hasta 8 agentes"
    ],
    "use /join for a private invitation" => [
        "请用 /join 输入私密邀请",
        "請用 /join 輸入私密邀請",
        "非公開の招待には /join を使ってください",
        "비공개 초대에는 /join을 사용하세요",
        "Usa /join para una invitación privada"
    ],
    "Mission chat   ·   PgUp/PgDn Read   ·   End Latest" => [
        "项目对话   ·   PgUp/PgDn 翻阅   ·   End 最新",
        "專案對話   ·   PgUp/PgDn 翻閱   ·   End 最新",
        "ミッションの会話   ·   PgUp/PgDn 閲覧   ·   End 最新",
        "미션 대화   ·   PgUp/PgDn 읽기   ·   End 최신",
        "Chat de misión   ·   PgUp/PgDn Leer   ·   End Último"
    ],
    "Connect an MCP client" => [
        "连接 MCP 客户端",
        "連線 MCP 使用者端",
        "MCP クライアントを接続",
        "MCP 클라이언트 연결",
        "Conectar un cliente MCP"
    ],
    "Use this executable as a local stdio server in a trusted client." => [
        "将本程序作为本地 stdio 服务接入可信客户端。",
        "將本程式作為本機 stdio 服務接入可信使用者端。",
        "信頼するクライアントでこの実行ファイルをローカル stdio サーバーとして使用します。",
        "신뢰하는 클라이언트에서 이 실행 파일을 로컬 stdio 서버로 사용하세요.",
        "Usa este ejecutable como servidor stdio local en un cliente de confianza."
    ],
    "Arguments  mcp   or   mcp --read-only" => [
        "参数  mcp   或   mcp --read-only",
        "參數  mcp   或   mcp --read-only",
        "引数  mcp   または   mcp --read-only",
        "인수  mcp   또는   mcp --read-only",
        "Argumentos  mcp   o   mcp --read-only"
    ],
    "Ask the client to call list_devices, then list_programs." => [
        "让客户端先调用 list_devices，再调用 list_programs。",
        "讓使用者端先調用 list_devices，再調用 list_programs。",
        "クライアントで list_devices、次に list_programs を呼び出してください。",
        "클라이언트에서 list_devices 다음에 list_programs를 호출하세요.",
        "Pide al cliente que llame a list_devices y después a list_programs."
    ],
    "Use /node on a worker, /grants to check access and /tasks @local to inspect work." => [
        "在工作节点上用 /node 启动，用 /grants 查看权限，用 /tasks @local 查看工作。",
        "在工作節點上用 /node 啟動，用 /grants 查看權限，用 /tasks @local 查看工作。",
        "ワーカーの起動は /node、許可の確認は /grants、作業の確認は /tasks @local です。",
        "워커에서 /node를 사용하고 /grants로 권한을, /tasks @local로 작업을 확인하세요.",
        "Usa /node en el nodo, /grants para ver permisos y /tasks @local para revisar tareas."
    ],
    "Full access can spend grant budget. Both modes can return shared data." => [
        "完整访问会消耗授权次数。两种模式均可返回共享数据。",
        "完整訪問會消耗授權次數。兩種模式均可返回共享資料。",
        "全権限では許可の予算を消費できます。どちらのモードも共有データを返せます。",
        "전체 권한은 승인 예산을 소모할 수 있습니다. 두 모드 모두 공유 데이터를 반환할 수 있습니다.",
        "El acceso completo puede consumir el presupuesto autorizado. Ambos modos pueden devolver datos compartidos."
    ],
    "Note saved locally. Use /history to read it." => [
        "笔记已保存到本机。用 /history 查看。",
        "筆記已儲存到本機。用 /history 查看。",
        "メモをローカルに保存しました。/history で読めます。",
        "메모를 로컬에 저장했습니다. /history에서 읽으세요.",
        "Nota guardada localmente. Léela en /history."
    ],
    "use /restart on the device itself" => [
        "请在目标设备本机使用 /restart",
        "請在目標裝置本機使用 /restart",
        "対象デバイスで /restart を使ってください",
        "해당 기기에서 /restart를 사용하세요",
        "Usa /restart en el propio dispositivo"
    ],
    "use /route @device HOST:PORT" => [
        "用法 /route @device HOST:PORT",
        "用法 /route @device HOST:PORT",
        "/route @device HOST:PORT を使用",
        "사용법 /route @device HOST:PORT",
        "Usa /route @device HOST:PORT"
    ],
    "select a paired device, not @local" => [
        "请选择已配对的其他设备",
        "請選擇已配對的其他裝置",
        "@local 以外のペアリング済みデバイスを選んでください",
        "@local 외의 페어링된 기기를 선택하세요",
        "Elige un dispositivo vinculado distinto de @local"
    ],
    "use /join --via HOST:PORT INVITATION" => [
        "用法 /join --via HOST:PORT INVITATION",
        "用法 /join --via HOST:PORT INVITATION",
        "/join --via HOST:PORT INVITATION を使用",
        "사용법 /join --via HOST:PORT INVITATION",
        "Usa /join --via HOST:PORT INVITATION"
    ],
    "enter HOST:PORT before the invitation" => [
        "请在邀请前填写 HOST:PORT",
        "請在邀請前填寫 HOST:PORT",
        "招待の前に HOST:PORT を入力してください",
        "초대 앞에 HOST:PORT를 입력하세요",
        "Escribe HOST:PORT antes de la invitación"
    ],
    "This invitation belongs to this device. Paste it on the other device." => [
        "这是本机发出的邀请。请粘贴到另一台设备。",
        "這是本機發出的邀請。請貼上到另一台裝置。",
        "これはこのデバイスの招待です。相手のデバイスに貼り付けてください。",
        "이 기기의 초대입니다. 상대 기기에 붙여넣으세요.",
        "Esta invitación pertenece a este dispositivo. Pégala en el otro."
    ],
    "Join this fleet?" => [
        "要加入此设备组吗？",
        "要加入此裝置組嗎？",
        "このグループに参加しますか？",
        "이 기기 그룹에 참여할까요?",
        "¿Unirse a este grupo?"
    ],
    "Confirm the owner identity on the other device." => [
        "请在另一台设备上核对所有者身份。",
        "請在另一台裝置上核對所有者身份。",
        "相手のデバイスで所有者の ID を確認してください。",
        "상대 기기에서 소유자 ID를 확인하세요.",
        "Confirma la identidad del propietario en el otro dispositivo."
    ],
    "Connect directly using the invitation or local discovery." => [
        "使用邀请或局域网发现直接连接。",
        "使用邀請或局域網發現直接連線。",
        "招待かローカル検出で直接接続します。",
        "초대 또는 로컬 검색으로 직접 연결합니다.",
        "Conexión directa mediante invitación o detección local."
    ],
    "The local worker will start after pairing. No script or model is authorized." => [
        "配对后会启动本机工作节点。不会授予脚本或模型权限。",
        "配對後會啟動本機工作節點。不會授予指令碼或模型權限。",
        "ペアリング後にローカルワーカーが起動します。スクリプトもモデルも許可されません。",
        "페어링 후 로컬 워커가 시작됩니다. 스크립트 실행이나 모델 호출은 허가되지 않습니다.",
        "El nodo local se iniciará al vincularse. No se autoriza ningún script ni modelo."
    ],
    "verify the ID in /fleet and enter at least its first 8 characters" => [
        "请在 /fleet 中核对 ID，并至少输入前 8 个字符",
        "請在 /fleet 中核對 ID，並至少輸入前 8 個字元",
        "/fleet で ID を確認し、先頭から 8 文字以上入力してください",
        "/fleet에서 ID를 확인하고 앞 8자 이상 입력하세요",
        "Verifica el ID en /fleet e introduce al menos los primeros 8 caracteres"
    ],
    "Approval recorded. Wait for the device to appear as paired in /fleet." => [
        "已记录批准。请等待设备在 /fleet 中显示为已配对。",
        "已紀錄批准。請等待裝置在 /fleet 中顯示為已配對。",
        "承認を記録しました。/fleet にペアリング済みと表示されるまでお待ちください。",
        "승인을 기록했습니다. /fleet에서 페어링됨으로 표시될 때까지 기다리세요.",
        "Aprobación registrada. Espera a que aparezca vinculado en /fleet."
    ],
    "CPU unknown" => [
        "CPU 未知",
        "CPU 未知",
        "CPU 不明",
        "CPU 알 수 없음",
        "CPU desconocida"
    ],
    "No local jobs yet." => [
        "暂无本机作业。",
        "暫無本機作業。",
        "ローカルジョブはまだありません。",
        "아직 로컬 작업이 없습니다.",
        "Aún no hay trabajos locales."
    ],
    "Local jobs" => [
        "本机作业",
        "本機作業",
        "ローカルジョブ",
        "로컬 작업",
        "Trabajos locales"
    ],
    "try /run compare mib=1..10 x5 --each --expect benchmark.json" => [
        "请尝试 /run compare mib=1..10 x5 --each --expect benchmark.json",
        "請嘗試 /run compare mib=1..10 x5 --each --expect benchmark.json",
        "/run compare mib=1..10 x5 --each --expect benchmark.json を試してください",
        "/run compare mib=1..10 x5 --each --expect benchmark.json 명령을 사용하세요",
        "Prueba /run compare mib=1..10 x5 --each --expect benchmark.json"
    ],
    "Use /save NAME while viewing an experiment." => [
        "查看实验时使用 /save NAME。",
        "查看實驗時使用 /save NAME。",
        "実験の表示中に /save NAME を使ってください。",
        "실험 화면에서 /save NAME을 사용하세요.",
        "Usa /save NAME mientras ves un experimento."
    ],
    "Workflows" => [
        "工作流",
        "工作流",
        "ワークフロー",
        "워크플로",
        "Flujos guardados"
    ],
    "All samples are complete." => [
        "所有样本均已完成。",
        "所有樣本均已完成。",
        "すべてのサンプルが完了しました。",
        "모든 샘플이 완료되었습니다.",
        "Se completaron todas las muestras."
    ],
    "Nothing to resume. Check /report for missing samples." => [
        "没有可恢复的任务。用 /report 查看缺失的样本。",
        "沒有可恢復的任務。用 /report 查看缺失的樣本。",
        "再開対象がありません。/report で欠落サンプルを確認してください。",
        "재개할 항목이 없습니다. /report에서 누락된 샘플을 확인하세요.",
        "No hay nada que reanudar. Consulta las muestras ausentes en /report."
    ],
    "Scheduling enabled." => [
        "已启用调度。",
        "已啟用調度。",
        "スケジュールを有効にしました。",
        "스케줄링을 활성화했습니다.",
        "Planificación activada."
    ],
    "use /setup to check local agents" => [
        "请用 /setup 检查本机 Agent",
        "請用 /setup 檢查本機 Agent",
        "/setup でローカルエージェントを確認してください",
        "/setup으로 로컬 에이전트를 확인하세요",
        "Comprueba los agentes locales con /setup"
    ],
    "Unknown means no current quota data. The CLI may still be usable." => [
        "未知表示暂无当前额度数据。CLI 仍可能可用。",
        "未知表示暫無目前額度資料。CLI 仍可能可用。",
        "「不明」は最新の利用枠データがない状態です。CLI は利用できる場合があります。",
        "알 수 없음은 최신 할당량 정보가 없다는 뜻입니다. CLI는 사용할 수 있습니다.",
        "«Desconocido» indica que faltan datos actuales de cuota. La CLI puede seguir disponible."
    ],
    "Use /refresh for a read-only Codex quota update." => [
        "用 /refresh 只读更新 Codex 额度。",
        "用 /refresh 只讀更新 Codex 額度。",
        "/refresh で Codex の利用枠を読み取り専用で更新します。",
        "/refresh로 Codex 할당량을 읽기 전용으로 갱신하세요.",
        "Usa /refresh para consultar la cuota actual de Codex en modo de solo lectura."
    ],
    "use /draft LANGUAGE GOAL" => [
        "用法为 /draft 语言 目标",
        "用法為 /draft 語言 目標",
        "/draft LANGUAGE GOAL を使用",
        "사용법 /draft LANGUAGE GOAL",
        "Usa /draft LANGUAGE GOAL"
    ],
    "use python, sh, bash, javascript or ruby" => [
        "请选择 python、sh、bash、javascript 或 ruby",
        "請選擇 python、sh、bash、javascript 或 ruby",
        "python、sh、bash、javascript、ruby のいずれかを使用",
        "python, sh, bash, javascript 또는 ruby 사용",
        "Usa python, sh, bash, javascript o ruby"
    ],
    "drafting uses local CLIs only" => [
        "生成草稿仅使用本机 CLI",
        "生成草稿僅使用本機 CLI",
        "下書きにはローカル CLI のみ利用できます",
        "초안 작성에는 로컬 CLI만 사용할 수 있습니다",
        "Los borradores solo admiten CLI locales"
    ],
    "Ask Pilot to draft a script?" => [
        "让 Pilot 起草脚本吗？",
        "讓 Pilot 起草指令碼嗎？",
        "Pilot にスクリプトの下書きを依頼しますか？",
        "Pilot에 스크립트 초안 작성을 요청할까요?",
        "¿Pedir a Pilot un borrador de script?"
    ],
    "Send the goal to a local CLI. Token cost unknown." => [
        "目标将发送至本机 CLI。Token 成本未知。",
        "目標將傳送至本機 CLI。Token 成本未知。",
        "ローカル CLI に目標を送信します。トークン消費量は不明です。",
        "로컬 CLI로 목표를 전송합니다. 토큰 사용량은 알 수 없습니다.",
        "Se envía el objetivo a una CLI local. Se desconoce el consumo de tokens."
    ],
    "Review the saved source before granting access. No job will start." => [
        "请在授权前审阅保存的源码。不会启动作业。",
        "請在授權前審閱儲存的原始碼。不會啟動作業。",
        "許可する前に保存済みのソースを確認してください。ジョブは開始しません。",
        "권한을 부여하기 전에 저장된 소스를 검토하세요. 작업은 시작되지 않습니다.",
        "Revisa el código guardado antes de autorizarlo. No se inicia ningún trabajo."
    ],
    "use /analyze QUESTION" => [
        "用法 /analyze QUESTION",
        "用法 /analyze QUESTION",
        "/analyze QUESTION を使用",
        "사용법 /analyze QUESTION",
        "Usa /analyze QUESTION"
    ],
    "Remote CLIs get the question, sample counts and verified group statistics including parameters. No raw files." => [
        "远程 CLI 将收到问题、样本数和含参数的已校验分组统计信息。不会发送原始文件。",
        "遠端 CLI 將收到問題、樣本數和含參數的已驗證分組統計資訊。不會傳送原始檔案。",
        "リモート CLI には質問、サンプル数、パラメーターを含む検証済みグループ統計を送ります。元のファイルは送りません。",
        "원격 CLI에는 질문, 샘플 수 및 매개변수가 포함된 검증된 그룹 통계를 전송합니다. 원본 파일은 전송하지 않습니다.",
        "Las CLI remotas reciben la pregunta, los recuentos y las estadísticas verificadas por grupo con parámetros. No reciben archivos originales."
    ],
    "Local CLIs get the record and verified measurements or small result files." => [
        "本机 CLI 将收到实验记录、已校验的测量值或小型结果文件。",
        "本機 CLI 將收到實驗紀錄、已驗證的測量值或小型結果檔案。",
        "ローカル CLI には記録と検証済み測定値、または小さな結果ファイルを送ります。",
        "로컬 CLI에는 기록과 검증된 측정값 또는 작은 결과 파일을 전송합니다.",
        "Las CLI locales reciben el registro y las mediciones verificadas o archivos de resultados pequeños."
    ],
    "Token cost unknown. Running jobs are unaffected." => [
        "Token 成本未知。不会影响运行中的作业。",
        "Token 成本未知。不會影響執行中的作業。",
        "トークン消費量は不明です。実行中のジョブに影響はありません。",
        "토큰 사용량은 알 수 없습니다. 실행 중인 작업에는 영향이 없습니다.",
        "Se desconoce el consumo de tokens. Los trabajos activos no se ven afectados."
    ],
    "Also send this excerpt to the selected CLIs, including any remote candidates." => [
        "此摘录也将发送给所选 CLI，包括远程候选项。",
        "此摘錄也將傳送給所選 CLI，包括遠端候選項。",
        "リモート候補も含め、選択した CLI にこの抜粋も送信します。",
        "원격 후보를 포함해 선택한 CLI에 이 발췌문도 전송합니다.",
        "Este extracto también se envía a las CLI seleccionadas, incluidas las remotas."
    ],
    "Review for sensitive data. Private notes are excluded." => [
        "请核对有无敏感信息。私密笔记不会发送。",
        "請核對有無敏感資訊。私密筆記不會傳送。",
        "機密情報がないか確認してください。非公開メモは除外されます。",
        "민감한 정보가 있는지 검토하세요. 비공개 메모는 제외됩니다.",
        "Comprueba si hay datos sensibles. Se excluyen las notas privadas."
    ],
    "Ask Pilot about this run?" => [
        "询问 Pilot 关于本次实验的问题吗？",
        "詢問 Pilot 關於本次實驗的問題嗎？",
        "この実行について Pilot に質問しますか？",
        "이 실행에 대해 Pilot에 질문할까요?",
        "¿Consultar a Pilot sobre esta ejecución?"
    ],
    "unknown command, see /help" => [
        "未知命令，请查看 /help",
        "未知命令，請查看 /help",
        "不明なコマンドです。/help を参照してください",
        "알 수 없는 명령입니다. /help를 확인하세요",
        "Orden desconocida. Consulta /help"
    ],
    "Share the goal and available grant names, parameters and platform details." => [
        "将分享目标、可用授权名、参数和平台详情。",
        "將分享目標、可用授權名、參數和平台詳情。",
        "目標、利用可能な許可名、パラメーター、プラットフォーム情報を共有します。",
        "목표, 사용 가능한 권한 이름, 매개변수 및 플랫폼 정보를 공유합니다.",
        "Se comparten el objetivo, los nombres de permisos disponibles, los parámetros y datos de la plataforma."
    ],
    "Token cost unknown. Review the plan before any work starts." => [
        "Token 成本未知。开始工作前请先审阅计划。",
        "Token 成本未知。開始工作前請先審閱計劃。",
        "トークン消費量は不明です。作業の開始前に計画を確認してください。",
        "토큰 사용량은 알 수 없습니다. 작업을 시작하기 전에 계획을 검토하세요.",
        "Se desconoce el consumo de tokens. Revisa el plan antes de iniciar el trabajo."
    ],
    "Use /run for a script-only experiment." => [
        "只运行脚本实验请用 /run。",
        "只執行指令碼實驗請用 /run。",
        "スクリプトのみの実験には /run を使ってください。",
        "스크립트 전용 실험은 /run을 사용하세요.",
        "Usa /run para un experimento solo con scripts."
    ],
    "Remote planning needs its own grant. Share only one mission's program choices and output names. No raw files." => [
        "远程规划需要单独授权。只分享一个项目的程序选项和输出文件名，不发送原始文件。",
        "遠端規劃需要單獨授權。只分享一個專案的程式選項和輸出檔案名，不傳送原始檔案。",
        "リモート計画には専用の許可が必要です。1 つのミッションのプログラム候補と出力名だけを共有します。元ファイルは送りません。",
        "원격 계획에는 별도 권한이 필요합니다. 미션 하나의 프로그램 후보와 출력 이름만 공유합니다. 원본 파일은 제외됩니다.",
        "La planificación remota requiere su propio permiso. Solo se comparten los programas disponibles y nombres de salida de una misión. Sin archivos originales."
    ],
    "Only existing grants can be used. For a new script, choose /design." => [
        "仅使用现有授权。需要新脚本时请选择 /design。",
        "僅使用現有授權。需要新指令碼時請選擇 /design。",
        "既存の許可のみ利用できます。新規スクリプトは /design で作成してください。",
        "기존 권한만 사용할 수 있습니다. 새 스크립트는 /design을 사용하세요.",
        "Solo se pueden usar permisos existentes. Para un script nuevo, elige /design."
    ],
    "Ask Pilot for a plan?" => [
        "请求 Pilot 生成计划吗？",
        "請求 Pilot 生成計劃嗎？",
        "Pilot に計画を依頼しますか？",
        "Pilot에 계획을 요청할까요?",
        "¿Pedir un plan a Pilot?"
    ],
    "Approved. Waiting for the device to join. No execution rights granted." => [
        "已批准。正在等待设备加入。未授予执行权限。",
        "已批准。正在等待裝置加入。未授予執行權限。",
        "承認しました。デバイスの参加を待機中です。実行権限は付与していません。",
        "승인했습니다. 기기가 참여할 때까지 기다립니다. 실행 권한은 부여되지 않았습니다.",
        "Aprobado. Esperando la incorporación del dispositivo. No se concedieron permisos de ejecución."
    ],
    "Request declined." => [
        "已拒绝申请。",
        "已拒絕申請。",
        "申請を却下しました。",
        "요청을 거절했습니다.",
        "Solicitud rechazada."
    ],
    "Stopped checking. Use /sent to resume. No job started." => [
        "已停止检查。用 /sent 继续。未启动作业。",
        "已停止檢查。用 /sent 繼續。未啟動作業。",
        "確認を停止しました。/sent で再開できます。ジョブは未開始です。",
        "확인을 중지했습니다. /sent로 재개하세요. 작업은 시작되지 않았습니다.",
        "Comprobación detenida. Reanuda con /sent. No se inició ningún trabajo."
    ],
    "Request closed. Reopen /fleet." => [
        "申请已关闭。请重新打开 /fleet。",
        "申請已關閉。請重新開啟 /fleet。",
        "申請を閉じました。/fleet を開き直してください。",
        "요청을 닫았습니다. /fleet을 다시 여세요.",
        "Solicitud cerrada. Vuelve a abrir /fleet."
    ],
    "\nSundancer will resume when the command exits." => [
        "\n命令退出后将返回 Sundancer。",
        "\n命令離開後將返回 Sundancer。",
        "\nコマンド終了後に Sundancer が再開します。",
        "\n명령이 끝나면 Sundancer가 재개됩니다.",
        "\nSundancer se reanudará cuando termine la orden."
    ],

    // models
    "found" => [
        "已找到",
        "已找到",
        "検出済み",
        "감지됨",
        "detectado"
    ],
    "not found" => [
        "未找到",
        "未找到",
        "未検出",
        "찾을 수 없음",
        "no detectado"
    ],
    "Custom model ID" => [
        "自定义模型名",
        "自訂模型名",
        "モデル ID を手入力",
        "사용자 지정 모델 ID",
        "ID de modelo personalizado"
    ],
    "Type ID" => [
        "手动输入",
        "手動輸入",
        "ID 入力",
        "ID 입력",
        "Escribir ID"
    ],
    "Analyst access revoked. In-flight calls can still finish." => [
        "已撤销分析权限。进行中的调用仍可完成。",
        "已撤銷分析權限。進行中的調用仍可完成。",
        "分析権限を取り消しました。進行中の呼び出しは完了できます。",
        "분석 권한을 철회했습니다. 진행 중인 호출은 완료될 수 있습니다.",
        "Acceso del analista revocado. Las llamadas activas pueden finalizar."
    ],
    "Use /agents list, /agents allow AGENT [CALLS] or /agents revoke AGENT" => [
        "用法 /agents list、/agents allow Agent [次数] 或 /agents revoke Agent",
        "用法 /agents list、/agents allow Agent [次數] 或 /agents revoke Agent",
        "/agents list、/agents allow AGENT [CALLS] または /agents revoke AGENT を使用",
        "/agents list, /agents allow AGENT [CALLS] 또는 /agents revoke AGENT 사용",
        "Usa /agents list, /agents allow AGENT [CALLS] o /agents revoke AGENT"
    ],
    "Choose 1 to 100 calls" => [
        "请选择 1 到 100 次调用",
        "請選擇 1 到 100 次調用",
        "呼び出し回数は 1～100 回で指定してください",
        "호출 횟수를 1~100회로 설정하세요",
        "Elige entre 1 y 100 llamadas"
    ],
    "Agent CLI missing. Check /setup." => [
        "未找到 Agent CLI，请检查 /setup。",
        "未找到 Agent CLI，請檢查 /setup。",
        "エージェント CLI がありません。/setup を確認してください。",
        "에이전트 CLI가 없습니다. /setup을 확인하세요.",
        "Falta la CLI del agente. Consulta /setup."
    ],
    "Replaces this analyst's local grant for the current mission. No calls start now." => [
        "替换此 Agent 在当前项目中的本机分析授权。现在不会发起调用。",
        "替換此 Agent 在目前專案中的本機分析授權。現在不會發起調用。",
        "このミッションの分析担当のローカル許可を置き換えます。今は呼び出しません。",
        "현재 미션에서 이 분석 에이전트의 로컬 권한을 대체합니다. 지금은 호출하지 않습니다.",
        "Sustituye el permiso local de este analista para la misión actual. No inicia llamadas ahora."
    ],
    "A reviewed plan may send its question, linked metrics, file names, checksums and earlier answers. No command execution." => [
        "经审阅的计划可发送问题、相关指标、文件名、校验值及先前回答。此权限不允许运行命令。",
        "經審閱的計劃可傳送問題、相關指標、檔案名、驗證值及先前回答。此權限不允許執行命令。",
        "確認済み計画から質問、関連指標、ファイル名、チェックサム、以前の回答が送信される場合があります。コマンドは実行しません。",
        "검토한 계획이 질문, 연결된 지표, 파일 이름, 체크섬 및 이전 답변을 전송할 수 있습니다. 명령을 실행할 수 없습니다.",
        "Un plan revisado puede enviar la pregunta, métricas relacionadas, nombres de archivo, sumas de verificación y respuestas previas. No permite ejecutar órdenes."
    ],
    "Allow a local analyst?" => [
        "允许本机分析 Agent 吗？",
        "允許本機分析 Agent 嗎？",
        "ローカル分析を許可しますか？",
        "로컬 분석 에이전트를 허용할까요?",
        "¿Autorizar a un analista local?"
    ],
    "No local analysts enabled." => [
        "暂无已授权的本机分析 Agent。",
        "暫無已授權的本機分析 Agent。",
        "許可済みのローカル分析担当はいません。",
        "허가된 로컬 분석 에이전트가 없습니다.",
        "No hay analistas locales habilitados."
    ],
    "Local analysts" => [
        "本机分析 Agent",
        "本機分析 Agent",
        "ローカル分析エージェント",
        "로컬 분석 에이전트",
        "Analistas locales"
    ],
    "No active grant in this mission." => [
        "当前项目中没有有效授权。",
        "目前專案中沒有有效授權。",
        "このミッションには有効な許可がありません。",
        "이 미션에는 활성 권한이 없습니다.",
        "No hay un permiso activo en esta misión."
    ],
    "Revoke local analyst access?" => [
        "撤销本机分析权限吗？",
        "撤銷本機分析權限嗎？",
        "ローカルの分析権限を取り消しますか？",
        "로컬 분석 권한을 철회할까요?",
        "¿Revocar el acceso del analista local?"
    ],

    // nearby
    "Request declined by the owner. No membership changed." => [
        "所有者已拒绝申请。设备组成员未变更。",
        "所有者已拒絕申請。裝置組成員未變更。",
        "所有者が拒否しました。参加状況に変更はありません。",
        "소유자가 요청을 거부했습니다. 구성원은 변경되지 않았습니다.",
        "El propietario rechazó la solicitud. No cambiaron los miembros."
    ],
    "The owner is not accepting requests. Open /pair on both devices and keep both windows open." => [
        "所有者当前未接受申请。请在两台设备上同时打开 /pair 并保持窗口开启。",
        "所有者目前未接受申請。請在兩台裝置上同時開啟 /pair 並保持視窗開啟。",
        "所有者は申請を受け付けていません。両方のデバイスで /pair を開いたままにしてください。",
        "소유자가 요청을 받지 않습니다. 두 기기에서 /pair 화면을 열어 두세요.",
        "El propietario no acepta solicitudes. Mantén /pair abierto en ambos dispositivos."
    ],
    "Pairing connection interrupted. Check that both workers run 1.4+ and reopen /pair, or use M for an invitation." => [
        "配对连接中断。请确认两个工作节点都运行 1.4 或更高版本，然后重新打开 /pair，也可按 M 使用邀请。",
        "配對連線中斷。請確認兩個工作節點都執行 1.4 或更高版本，然後重新開啟 /pair，也可按 M 使用邀請。",
        "ペアリングの接続が切れました。両方のワーカーが 1.4 以降か確認して /pair を開き直すか、M で招待してください。",
        "페어링 연결이 끊겼습니다. 두 워커 모두 버전 1.4 이상인지 확인하고 /pair 를 다시 열거나 M 키로 초대하세요.",
        "Se cortó la conexión. Comprueba que ambos nodos usen la versión 1.4 o posterior y vuelve a abrir /pair o pulsa M para invitar."
    ],
    "Pairing was interrupted. Check /fleet before retrying." => [
        "配对已中断。重试前请查看 /fleet。",
        "配對已中斷。重試前請查看 /fleet。",
        "ペアリングが中断しました。再試行前に /fleet を確認してください。",
        "페어링이 중단됐습니다. 다시 시도하기 전에 /fleet 을 확인하세요.",
        "Se interrumpió el emparejamiento. Consulta /fleet antes de reintentar."
    ],
    "Pair device" => [
        "配对设备",
        "配對裝置",
        "デバイスをペアリング",
        "기기 페어링",
        "Emparejar dispositivo"
    ],
    "This worker supports invitations only." => [
        "此工作节点仅支持邀请配对。",
        "此工作節點僅支援邀請配對。",
        "このワーカーは招待のみに対応しています。",
        "이 워커는 초대만 지원합니다.",
        "Este nodo solo acepta invitaciones."
    ],
    "Use /restart on this device with Sundancer 1.4+ for nearby pairing." => [
        "请在本机用 Sundancer 1.4 或更高版本执行 /restart，再使用附近配对。",
        "請在本機用 Sundancer 1.4 或更高版本執行 /restart，再使用附近配對。",
        "近くのデバイスとペアリングするには、このデバイスで Sundancer 1.4 以降の /restart を実行してください。",
        "주변 기기와 페어링하려면 이 기기에서 Sundancer 1.4 이상으로 /restart 를 실행하세요.",
        "Ejecuta /restart con Sundancer 1.4 o posterior en este dispositivo para detectar equipos cercanos."
    ],
    "To pair now, send a private invitation to the other device." => [
        "要立即配对，请私下向另一台设备发送邀请。",
        "要立即配對，請私下向另一台裝置傳送邀請。",
        "今すぐペアリングするには相手に非公開で招待を送ってください。",
        "지금 페어링하려면 상대 기기에 초대를 비공개로 보내세요.",
        "Para emparejar ahora, envía una invitación en privado al otro dispositivo."
    ],
    "M View   C Copy invitation   Esc" => [
        "M 查看   C 复制邀请   Esc",
        "M 查看   C 複製邀請   Esc",
        "M 表示   C 招待をコピー   Esc",
        "M 보기   C 초대 복사   Esc",
        "M Ver   C Copiar invitación   Esc"
    ],
    "Finishing pairing" => [
        "正在完成配对",
        "正在完成配對",
        "ペアリングを完了中",
        "페어링 마무리 중",
        "Completando el emparejamiento"
    ],
    "Esc Close" => [
        "Esc 关闭",
        "Esc 關閉",
        "Esc 閉じる",
        "Esc 닫기",
        "Esc Cerrar"
    ],
    "Use an invitation" => [
        "使用邀请",
        "使用邀請",
        "招待を使用",
        "초대 사용",
        "Usar invitación"
    ],
    "The other worker did not advertise nearby pairing." => [
        "对方工作节点未声明支持附近配对。",
        "對方工作節點未聲明支援附近配對。",
        "相手は近くのデバイスとのペアリングに対応していると通知していません。",
        "상대 워커가 근거리 페어링을 알리지 않았습니다.",
        "El otro nodo no anunció el emparejamiento por proximidad."
    ],
    "On the owner, open /pair and copy the invitation with C." => [
        "请在所有者设备打开 /pair 并按 C 复制邀请。",
        "請在所有者裝置開啟 /pair 並按 C 複製邀請。",
        "所有者側で /pair を開き、C で招待をコピーしてください。",
        "소유자 기기에서 /pair 를 열고 C 키로 초대를 복사하세요.",
        "En el equipo del propietario, abre /pair y pulsa C para copiar la invitación."
    ],
    "Paste it here at an empty prompt. Check both full IDs before approving." => [
        "将邀请粘贴到这里的空输入框中。批准前请核对双方完整 ID。",
        "將邀請貼上到這裡的空輸入欄中。批准前請核對雙方完整 ID。",
        "空の入力欄に貼り付けてください。承認前に両方の ID を全文照合してください。",
        "빈 입력란에 붙여 넣으세요. 승인하기 전에 두 ID 전체를 대조하세요.",
        "Pégala en la línea de entrada vacía. Compara ambos identificadores completos antes de aprobar."
    ],
    "For nearby pairing, update and restart both workers with Sundancer 1.4+." => [
        "如要使用附近配对，请将两端更新到 Sundancer 1.4 或更高版本，并重启工作节点。",
        "如要使用附近配對，請將兩端更新到 Sundancer 1.4 或更高版本，並重新啟動工作節點。",
        "近くのデバイスとペアリングするには、両方のワーカーを Sundancer 1.4 以降に更新して再起動してください。",
        "근거리 페어링을 사용하려면 두 워커를 Sundancer 1.4 이상으로 업데이트하고 다시 시작하세요.",
        "Para detectar equipos cercanos, actualiza y reinicia ambos nodos con Sundancer 1.4 o posterior."
    ],
    "Compare both full IDs on the other screen." => [
        "请在另一台设备上核对双方的完整 ID。",
        "請在另一台裝置上核對雙方的完整 ID。",
        "もう一方の画面と両方の ID を全文照合してください。",
        "다른 화면의 두 ID 전체와 대조하세요.",
        "Compara los dos identificadores completos con los de la otra pantalla."
    ],
    "Your ID" => [
        "你的 ID",
        "你的 ID",
        "自分の ID",
        "내 ID",
        "Tu ID"
    ],
    "Joining device" => [
        "申请加入的设备",
        "申請加入的裝置",
        "参加するデバイス",
        "참여할 기기",
        "Dispositivo que se incorpora"
    ],
    "Fleet owner" => [
        "设备组所有者",
        "裝置組所有者",
        "フリート所有者",
        "플릿 소유자",
        "Propietario de la flota"
    ],
    "Membership only. No execution, files or model access." => [
        "仅加入设备组。不会授予执行、文件或模型访问权限。",
        "僅加入裝置組。不會授予執行、檔案或模型訪問權限。",
        "参加のみ。実行、ファイル、モデルへのアクセスは許可されません。",
        "가입만 허용합니다. 실행, 파일 및 모델 접근 권한은 없습니다.",
        "Solo permite unirse. No da acceso a la ejecución, los archivos ni los modelos."
    ],
    "Device unavailable. No membership changed." => [
        "设备不可用。设备组成员未变更。",
        "裝置不可用。裝置組成員未變更。",
        "デバイスが利用できません。参加状況に変更はありません。",
        "기기를 사용할 수 없습니다. 구성원은 변경되지 않았습니다.",
        "Dispositivo no disponible. No cambiaron los miembros."
    ],
    "Y Approve   N Reject   Esc Back" => [
        "Y 批准   N 拒绝   Esc 返回",
        "Y 批准   N 拒絕   Esc 返回",
        "Y 承認   N 拒否   Esc 戻る",
        "Y 승인   N 거부   Esc 뒤로",
        "Y Aprobar   N Rechazar   Esc Volver"
    ],
    "Y Request to join   Esc Back" => [
        "Y 申请加入   Esc 返回",
        "Y 申請加入   Esc 返回",
        "Y 参加を申請   Esc 戻る",
        "Y 가입 요청   Esc 뒤로",
        "Y Solicitar acceso   Esc Volver"
    ],
    "Review nearby request" => [
        "审阅附近设备的申请",
        "審閱附近裝置的申請",
        "近くのデバイスの申請を確認",
        "주변 기기 요청 검토",
        "Revisar solicitud cercana"
    ],
    "Join nearby fleet?" => [
        "加入附近的设备组吗？",
        "加入附近的裝置組嗎？",
        "近くのフリートに参加しますか？",
        "주변 플릿에 가입할까요?",
        "¿Unirse a la flota cercana?"
    ],
    "Request received. R to review." => [
        "收到配对申请。按 R 审阅。",
        "收到配對申請。按 R 審閱。",
        "申請を受信しました。R で確認。",
        "요청이 도착했습니다. R 키로 검토하세요.",
        "Solicitud recibida. Pulsa R para revisarla."
    ],
    "Choose this owner on the device that is joining." => [
        "请在要加入的设备上选择本机作为所有者。",
        "請在要加入的裝置上選擇本機作為所有者。",
        "参加するデバイスでこの所有者を選んでください。",
        "가입할 기기에서 이 소유자를 선택하세요.",
        "Selecciona a este propietario en el dispositivo que se incorpora."
    ],
    "Select the fleet owner to join." => [
        "请选择要加入的设备组所有者。",
        "請選擇要加入的裝置組所有者。",
        "参加先のフリート所有者を選択してください。",
        "가입할 플릿의 소유자를 선택하세요.",
        "Selecciona el propietario de la flota a la que quieres unirte."
    ],
    "Incoming request" => [
        "收到申请",
        "收到申請",
        "受信した申請",
        "수신 요청",
        "Solicitud entrante"
    ],
    "Invitation only" => [
        "仅限邀请",
        "僅限邀請",
        "招待のみ",
        "초대만 가능",
        "Solo invitación"
    ],
    "Device gone. ↑↓ to reselect." => [
        "设备已离线。按 ↑↓ 重新选择。",
        "裝置已離線。按 ↑↓ 重新選擇。",
        "デバイスが見つかりません。↑↓ で再選択。",
        "기기가 사라졌습니다. ↑↓ 로 다시 선택하세요.",
        "El dispositivo desapareció. Vuelve a elegir con ↑↓."
    ],
    "Multicast unavailable. Use M." => [
        "组播不可用。请按 M。",
        "組播不可用。請按 M。",
        "マルチキャストが利用できません。M を押してください。",
        "멀티캐스트를 사용할 수 없습니다. M 키를 누르세요.",
        "Multidifusión no disponible. Pulsa M."
    ],
    "Looking for devices on your LAN…" => [
        "正在局域网内查找设备…",
        "正在局域網內查找裝置…",
        "LAN 上のデバイスを検索中…",
        "LAN에서 기기를 찾는 중…",
        "Buscando dispositivos en la red local…"
    ],
    "Open /pair on the other device." => [
        "请在另一台设备上打开 /pair。",
        "請在另一台裝置上開啟 /pair。",
        "相手のデバイスで /pair を開いてください。",
        "다른 기기에서 /pair 를 여세요.",
        "Abre /pair en el otro dispositivo."
    ],
    "M Manual   C Copy invitation" => [
        "M 手动   C 复制邀请",
        "M 手動   C 複製邀請",
        "M 手動   C 招待をコピー",
        "M 수동   C 초대 복사",
        "M Manual   C Copiar invitación"
    ],
    "M Manual invitation   ·   C Copy invitation" => [
        "M 手动邀请   ·   C 复制邀请",
        "M 手動邀請   ·   C 複製邀請",
        "M 手動招待   ·   C 招待をコピー",
        "M 수동 초대   ·   C 초대 복사",
        "M Invitación manual   ·   C Copiar invitación"
    ],
    "↑↓ Pick   Enter Review   Esc" => [
        "↑↓ 选择   Enter 审阅   Esc",
        "↑↓ 選擇   Enter 審閱   Esc",
        "↑↓ 選択   Enter 確認   Esc",
        "↑↓ 선택   Enter 검토   Esc",
        "↑↓ Elegir   Enter Revisar   Esc"
    ],
    "↑↓ Choose   Enter Review   PgDn Your ID   Esc Close" => [
        "↑↓ 选择   Enter 审阅   PgDn 本机 ID   Esc 关闭",
        "↑↓ 選擇   Enter 審閱   PgDn 本機 ID   Esc 關閉",
        "↑↓ 選択   Enter 確認   PgDn 自分の ID   Esc 閉じる",
        "↑↓ 선택   Enter 검토   PgDn 내 ID   Esc 닫기",
        "↑↓ Elegir   Enter Revisar   PgDn Tu ID   Esc Cerrar"
    ],
    "Close or reopen /pair" => [
        "关闭或重新打开 /pair",
        "關閉或重新開啟 /pair",
        "閉じるか /pair を開き直す",
        "닫거나 /pair 다시 열기",
        "Cerrar o volver a abrir /pair"
    ],
    "Request declined. No membership changed." => [
        "已拒绝申请。设备组成员未变更。",
        "已拒絕申請。裝置組成員未變更。",
        "申請を拒否しました。参加状況に変更はありません。",
        "요청을 거부했습니다. 구성원은 변경되지 않았습니다.",
        "Solicitud rechazada. No cambiaron los miembros."
    ],

    // picker
    "↑↓ Scroll   Esc Back" => [
        "↑↓ 滚动   Esc 返回",
        "↑↓ 滾動   Esc 返回",
        "↑↓ スクロール   Esc 戻る",
        "↑↓ 스크롤   Esc 뒤로",
        "↑↓ Desplazar   Esc Volver"
    ],
    "Program details" => [
        "程序详情",
        "程式詳情",
        "プログラムの詳細",
        "프로그램 세부 정보",
        "Detalles del programa"
    ],
    "T Draft task  L Tasks  Esc Back" => [
        "T 起草任务  L 任务  Esc 返回",
        "T 起草任務  L 任務  Esc 返回",
        "T タスクを下書き  L タスク  Esc 戻る",
        "T 작업 초안  L 작업 목록  Esc 뒤로",
        "T Preparar tarea  L Tareas  Esc Volver"
    ],
    "A Request  L Tasks  Esc Back" => [
        "A 申请  L 任务  Esc 返回",
        "A 申請  L 任務  Esc 返回",
        "A 申請  L タスク  Esc 戻る",
        "A 요청  L 작업  Esc 뒤로",
        "A Solicitar  L Tareas  Esc Volver"
    ],
    "Actions" => [
        "操作",
        "操作",
        "操作",
        "작업 메뉴",
        "Acciones"
    ],
    "Review pairing" => [
        "审阅配对",
        "審閱配對",
        "ペアリングを確認",
        "페어링 검토",
        "Revisar emparejamiento"
    ],
    "Check the requesting device" => [
        "核对申请设备",
        "核對申請裝置",
        "申請元のデバイスを確認",
        "요청 기기 확인",
        "Comprobar el dispositivo solicitante"
    ],
    "Review scripts" => [
        "审阅脚本",
        "審閱指令碼",
        "スクリプトを確認",
        "스크립트 검토",
        "Revisar scripts"
    ],
    "See pending requests" => [
        "查看待审申请",
        "查看待審申請",
        "保留中の申請を確認",
        "대기 요청 보기",
        "Ver solicitudes pendientes"
    ],
    "View new grants" => [
        "查看新授权",
        "查看新授權",
        "新しい許可を見る",
        "새 권한 보기",
        "Ver permisos nuevos"
    ],
    "Inspect newly approved programs" => [
        "检查新批准的程序",
        "檢查新批准的程式",
        "新たに承認されたプログラムを確認",
        "새로 승인한 프로그램 확인",
        "Examinar programas recién aprobados"
    ],
    "Name, check resources and review grants" => [
        "命名、检查资源并查看授权",
        "命名、檢查資源並查看授權",
        "名前を付け、リソースと許可を確認",
        "이름 지정, 리소스 확인 및 권한 검토",
        "Asignar nombre y revisar recursos y permisos"
    ],
    "Paired" => [
        "已配对",
        "已配對",
        "ペアリング済み",
        "페어링됨",
        "Emparejado"
    ],
    "Last direct task" => [
        "上次的单个任务",
        "上次的單個任務",
        "直近の直接タスク",
        "최근 직접 작업",
        "Última tarea directa"
    ],
    "Ask about this run" => [
        "询问本次实验",
        "詢問本次實驗",
        "この実行について質問",
        "이 실행에 질문하기",
        "Preguntar por esta ejecución"
    ],
    "Ask a follow-up" => [
        "追问",
        "追問",
        "続けて質問",
        "추가 질문하기",
        "Hacer otra pregunta"
    ],
    "Review the previous answer before sharing" => [
        "分享前审阅上次回答",
        "分享前審閱上次回答",
        "共有前に前の回答を確認",
        "공유 전 이전 답변 검토",
        "Revisar la respuesta anterior antes de compartirla"
    ],
    "Read conversation" => [
        "阅读对话",
        "閱讀對話",
        "会話を読む",
        "대화 읽기",
        "Leer conversación"
    ],
    "Reopen saved answers locally" => [
        "在本机打开已保存回答",
        "在本機開啟已儲存回答",
        "保存した回答をローカルで開く",
        "저장한 답변을 로컬에서 다시 열기",
        "Reabrir respuestas guardadas en este equipo"
    ],
    "Verify results" => [
        "校验结果",
        "驗證結果",
        "結果を検証",
        "결과 검증",
        "Verificar resultados"
    ],
    "Check files against receipts" => [
        "对照回执核对文件",
        "對照回執核對檔案",
        "ファイルを実行記録と照合",
        "파일과 영수증 대조",
        "Contrastar archivos con comprobantes"
    ],
    "Switch run" => [
        "切换实验",
        "切換實驗",
        "実行を切り替え",
        "실행 전환",
        "Cambiar de ejecución"
    ],
    "Find a run or a saved answer" => [
        "查找实验或保存的回答",
        "查找實驗或儲存的回答",
        "実行または保存した回答を検索",
        "실행 또는 저장한 답변 찾기",
        "Buscar una ejecución o una respuesta guardada"
    ],
    "New plan" => [
        "新计划",
        "新計劃",
        "新しいプラン",
        "새 계획",
        "Nuevo plan"
    ],
    "Describe another goal" => [
        "描述另一个目标",
        "描述另一個目標",
        "別の目標を説明",
        "다른 목표 설명",
        "Describir otro objetivo"
    ],
    "New goal" => [
        "新目标",
        "新目標",
        "新しい目標",
        "새 목표",
        "Nuevo objetivo"
    ],
    "Review master plan" => [
        "审阅主 Agent 计划",
        "審閱主 Agent 計劃",
        "マスタープランを確認",
        "마스터 계획 검토",
        "Revisar el plan principal"
    ],
    "Open the latest pending proposal" => [
        "打开最新待审提案",
        "開啟最新待審提案",
        "保留中の最新の提案を開く",
        "최근 대기 중인 제안 열기",
        "Abrir la última propuesta pendiente"
    ],
    "Leave mission chat" => [
        "退出项目对话",
        "離開專案對話",
        "ミッションチャットを終了",
        "미션 대화 나가기",
        "Salir del chat de la misión"
    ],
    "Return to the run view" => [
        "返回实验视图",
        "返回實驗視圖",
        "実行画面に戻る",
        "실행 화면으로 돌아가기",
        "Volver a la ejecución"
    ],
    "Mission chat" => [
        "项目对话",
        "專案對話",
        "ミッションチャット",
        "미션 대화",
        "Chat de la misión"
    ],
    "One master for many devices and tasks" => [
        "一个主 Agent 管理多台设备和多个任务",
        "一個主 Agent 管理多台裝置和多個任務",
        "1 つのマスターで複数のデバイスとタスクを管理",
        "마스터 하나로 여러 기기와 작업 관리",
        "Un agente principal para varios dispositivos y tareas"
    ],
    "Results and pending approvals" => [
        "结果和待审批申请",
        "結果和待審批申請",
        "結果と承認待ち",
        "결과 및 승인 대기",
        "Resultados y aprobaciones pendientes"
    ],
    "Switch mission chat" => [
        "切换项目对话",
        "切換專案對話",
        "ミッションチャットを切り替え",
        "미션 대화 전환",
        "Cambiar de chat de misión"
    ],
    "Find a conversation or pending plan" => [
        "查找对话或待审批计划",
        "查找對話或待審批計劃",
        "会話または保留中のプランを検索",
        "대화 또는 대기 중인 계획 찾기",
        "Buscar una conversación o un plan pendiente"
    ],
    "Pair a device" => [
        "配对设备",
        "配對裝置",
        "デバイスをペアリング",
        "기기 페어링",
        "Emparejar un dispositivo"
    ],
    "Accept authorized work here" => [
        "允许本机接受已授权的工作",
        "允許本機接受已授權的工作",
        "このデバイスで許可済みの仕事を受け付ける",
        "여기서 허가된 작업 수락",
        "Aceptar trabajo autorizado en este equipo"
    ],
    "Browse permissions and draft a task" => [
        "浏览权限并起草任务",
        "瀏覽權限並起草任務",
        "許可を確認してタスクを準備",
        "권한 확인 및 작업 초안 작성",
        "Ver permisos y preparar una tarea"
    ],
    "Direct tasks" => [
        "单个任务",
        "單個任務",
        "直接タスク",
        "직접 작업",
        "Tareas directas"
    ],
    "Select a device to check its tasks" => [
        "选择要查看任务的设备",
        "選擇要查看任務的裝置",
        "デバイスを選択してタスクを確認",
        "기기를 선택해 작업 확인",
        "Elegir un dispositivo para ver sus tareas"
    ],
    "Result files" => [
        "结果文件",
        "結果檔案",
        "結果ファイル",
        "결과 파일",
        "Archivos de resultados"
    ],
    "Preview and download verified outputs" => [
        "预览并下载已校验的输出",
        "預覽並下載已驗證的輸出",
        "検証済みの出力をプレビューしてダウンロード",
        "검증한 출력 미리 보기 및 다운로드",
        "Previsualizar y descargar resultados verificados"
    ],
    "Recent activity" => [
        "最近动态",
        "最近動態",
        "最近のアクティビティ",
        "최근 활동",
        "Actividad reciente"
    ],
    "Inspect pipelines, matrices and tasks" => [
        "查看流水线、实验矩阵和单个任务",
        "查看流水線、實驗矩陣和單個任務",
        "パイプライン、マトリックス、タスクを確認",
        "파이프라인, 매트릭스 및 작업 확인",
        "Revisar flujos, matrices y tareas"
    ],
    "Request access" => [
        "申请授权",
        "申請授權",
        "アクセスを申請",
        "접근 권한 요청",
        "Solicitar acceso"
    ],
    "Prepare one script for review" => [
        "准备单个待审脚本",
        "準備單個待審指令碼",
        "確認用にスクリプトを 1 つ準備",
        "검토할 스크립트 하나 준비",
        "Preparar un script para revisión"
    ],
    "Inspect a worker, name it or check access" => [
        "检查工作节点、命名或查看权限",
        "檢查工作節點、命名或查看權限",
        "ワーカーの確認、命名、許可の照会",
        "워커 점검, 이름 지정 또는 권한 확인",
        "Inspeccionar un nodo, asignarle nombre o comprobar el acceso"
    ],
    "Device check" => [
        "设备检查",
        "裝置檢查",
        "デバイスの診断",
        "기기 점검",
        "Comprobar dispositivos"
    ],
    "Check connections and interpreters" => [
        "检查连接和解释器",
        "檢查連線和解釋器",
        "接続とインタープリターを確認",
        "연결 및 인터프리터 확인",
        "Comprobar conexiones e intérpretes"
    ],
    "Set up agents" => [
        "配置 Agent",
        "設定 Agent",
        "エージェントを設定",
        "에이전트 설정",
        "Configurar agentes"
    ],
    "Choose agent" => [
        "选择 Agent",
        "選擇 Agent",
        "エージェントを選択",
        "에이전트 선택",
        "Elegir agente"
    ],
    "Select the default local planner" => [
        "选择默认本机规划器",
        "選擇預設本機規劃器",
        "既定のローカルプランナーを選択",
        "기본 로컬 플래너 선택",
        "Elegir el planificador local predeterminado"
    ],
    "Usage and quota" => [
        "用量和额度",
        "用量和額度",
        "使用量と上限",
        "사용량 및 한도",
        "Uso y cuota"
    ],
    "Read recorded model usage" => [
        "查看模型用量记录",
        "查看模型用量紀錄",
        "記録されたモデル使用量を確認",
        "기록된 모델 사용량 확인",
        "Consultar el uso de modelos registrado"
    ],
    "Refresh Codex quota" => [
        "刷新 Codex 额度",
        "重新整理 Codex 額度",
        "Codex の上限情報を更新",
        "Codex 한도 새로고침",
        "Actualizar cuota de Codex"
    ],
    "No model call" => [
        "不调用模型",
        "不調用模型",
        "モデル呼び出しなし",
        "모델 호출 없음",
        "Sin llamar al modelo"
    ],
    "Pair another device" => [
        "配对其他设备",
        "配對其他裝置",
        "別のデバイスをペアリング",
        "다른 기기 페어링",
        "Emparejar otro dispositivo"
    ],
    "CPU comparison" => [
        "CPU 对比实验",
        "CPU 對比實驗",
        "CPU 比較",
        "CPU 비교",
        "Comparación de CPU"
    ],
    "Review the included benchmark" => [
        "审阅内置基准测试",
        "審閱內置基準測試",
        "付属のベンチマークを確認",
        "기본 제공 벤치마크 검토",
        "Revisar la prueba de rendimiento incluida"
    ],
    "Connect an agent" => [
        "接入 Agent",
        "接入 Agent",
        "エージェントを接続",
        "에이전트 연결",
        "Conectar un agente"
    ],
    "Show local MCP settings" => [
        "查看本机 MCP 设置",
        "查看本機 MCP 設定",
        "ローカル MCP 設定を表示",
        "로컬 MCP 설정 표시",
        "Ver configuración local de MCP"
    ],
    "Appearance" => [
        "外观",
        "外觀",
        "外観",
        "모양",
        "Apariencia"
    ],
    "Change the terminal theme" => [
        "更改终端主题",
        "更改終端機主題",
        "ターミナルのテーマを変更",
        "터미널 테마 변경",
        "Cambiar el tema de la terminal"
    ],
    "Choose a language or follow the system" => [
        "选择界面语言或跟随系统",
        "選擇介面語言或跟隨系統",
        "表示言語を選択または自動検出",
        "표시 언어 선택 또는 자동 감지",
        "Elegir el idioma o usar la detección automática"
    ],
    "Help" => [
        "帮助",
        "幫助",
        "ヘルプ",
        "도움말",
        "Ayuda"
    ],
    "See commands and examples" => [
        "查看命令和示例",
        "查看命令和示例",
        "コマンドと使用例を表示",
        "명령 및 예제 보기",
        "Ver comandos y ejemplos"
    ],
    "Experiments" => [
        "实验",
        "實驗",
        "実験",
        "실험",
        "Experimentos"
    ],
    "No experiments yet. See /help." => [
        "暂无实验。请查看 /help。",
        "暫無實驗。請查看 /help。",
        "実験はまだありません。/help を参照してください。",
        "아직 실험이 없습니다. /help 를 확인하세요.",
        "Todavía no hay experimentos. Consulta /help."
    ],
    "Press Ctrl+C again to exit" => [
        "再按一次 Ctrl+C 退出",
        "再按一次 Ctrl+C 離開",
        "終了するにはもう一度 Ctrl+C",
        "종료하려면 Ctrl+C 를 다시 누르세요",
        "Pulsa Ctrl+C otra vez para salir"
    ],
    "↑↓ Pick   Enter Save   ← Back" => [
        "↑↓ 选择   Enter 保存   ← 返回",
        "↑↓ 選擇   Enter 儲存   ← 返回",
        "↑↓ 選択   Enter 保存   ← 戻る",
        "↑↓ 선택   Enter 저장   ← 뒤로",
        "↑↓ Elegir   Enter Guardar   ← Volver"
    ],
    "↑↓ Pick   Enter Open   H History   Esc Back" => [
        "↑↓ 选择   Enter 打开   H 历史   Esc 返回",
        "↑↓ 選擇   Enter 開啟   H 歷史   Esc 返回",
        "↑↓ 選択   Enter 開く   H 履歴   Esc 戻る",
        "↑↓ 선택   Enter 열기   H 기록   Esc 뒤로",
        "↑↓ Elegir   Enter Abrir   H Historial   Esc Volver"
    ],
    "↑↓ Pick   Enter Select   Esc Back" => [
        "↑↓ 选择   Enter 确定   Esc 返回",
        "↑↓ 選擇   Enter 確定   Esc 返回",
        "↑↓ 選択   Enter 決定   Esc 戻る",
        "↑↓ 이동   Enter 선택   Esc 뒤로",
        "↑↓ Elegir   Enter Seleccionar   Esc Volver"
    ],
    "↑↓ Pick  Enter Open  H History  Esc" => [
        "↑↓ 选择  Enter 打开  H 历史  Esc",
        "↑↓ 選擇  Enter 開啟  H 歷史  Esc",
        "↑↓ 選択  Enter 開く  H 履歴  Esc",
        "↑↓ 선택  Enter 열기  H 기록  Esc",
        "↑↓ Elegir  Enter Abrir  H Historial  Esc"
    ],
    "Edit your message before sending" => [
        "发送前可编辑消息",
        "傳送前可編輯訊息",
        "送信前にメッセージを編集",
        "보내기 전에 메시지 편집",
        "Edita el mensaje antes de enviarlo"
    ],
    "Task no longer available. Check /tasks." => [
        "此任务已不可用。请查看 /tasks。",
        "此任務已不可用。請查看 /tasks。",
        "タスクが見つかりません。/tasks で確認してください。",
        "작업을 더 이상 사용할 수 없습니다. /tasks 를 확인하세요.",
        "La tarea ya no está disponible. Consulta /tasks."
    ],

    // pipelines
    "Reading recent work…" => [
        "正在读取最近的工作…",
        "正在讀取最近的工作…",
        "最近の作業を読み込み中…",
        "최근 작업을 읽는 중…",
        "Leyendo el trabajo reciente…"
    ],
    "Checking stage permissions and resources…" => [
        "正在检查各阶段的权限和资源…",
        "正在檢查各階段的權限和資源…",
        "ステージの許可とリソースを確認中…",
        "단계별 권한과 리소스 확인 중…",
        "Comprobando permisos y recursos de las etapas…"
    ],
    "Starting pipeline…" => [
        "正在启动流水线…",
        "正在啟動流水線…",
        "パイプラインを開始中…",
        "파이프라인 시작 중…",
        "Iniciando el flujo…"
    ],
    "Requesting cancellation…" => [
        "正在请求取消…",
        "正在請求取消…",
        "キャンセルを要求中…",
        "취소 요청 중…",
        "Solicitando cancelación…"
    ],
    "Resuming pipeline…" => [
        "正在恢复流水线…",
        "正在恢復流水線…",
        "パイプラインを再開中…",
        "파이프라인 재개 중…",
        "Reanudando el flujo…"
    ],
    "Y Cancel pipeline   Esc Back" => [
        "Y 取消流水线   Esc 返回",
        "Y 取消流水線   Esc 返回",
        "Y パイプラインをキャンセル   Esc 戻る",
        "Y 파이프라인 취소   Esc 뒤로",
        "Y Cancelar flujo   Esc Volver"
    ],
    "Y Resume   Esc Back" => [
        "Y 恢复   Esc 返回",
        "Y 恢復   Esc 返回",
        "Y 再開   Esc 戻る",
        "Y 재개   Esc 뒤로",
        "Y Reanudar   Esc Volver"
    ],
    "Y Start pipeline   Esc Back" => [
        "Y 启动流水线   Esc 返回",
        "Y 啟動流水線   Esc 返回",
        "Y パイプラインを開始   Esc 戻る",
        "Y 파이프라인 시작   Esc 뒤로",
        "Y Iniciar flujo   Esc Volver"
    ],
    "select a regular JSON pipeline file" => [
        "请选择普通 JSON 流水线文件",
        "請選擇普通 JSON 流水線檔案",
        "通常の JSON パイプラインファイルを選択してください",
        "일반 JSON 파이프라인 파일을 선택하세요",
        "Selecciona un archivo JSON normal con la definición del flujo"
    ],
    "unclosed quote" => [
        "引号未闭合",
        "引號未閉合",
        "引用符が閉じていません",
        "닫히지 않은 따옴표",
        "Falta cerrar las comillas"
    ],
    "pipeline already ended" => [
        "流水线已结束",
        "流水線已結束",
        "パイプラインは終了しています",
        "파이프라인이 이미 끝났습니다",
        "El flujo ya terminó"
    ],
    "Stop new work and request cancellation of running tasks. In-flight model calls may finish." => [
        "停止新工作，并请求取消运行中的任务。已发出的模型调用可能仍会完成。",
        "停止新工作，並請求取消執行中的任務。已發出的模型調用可能仍會完成。",
        "新しい作業を止め、実行中のタスクのキャンセルを要求します。進行中のモデル呼び出しは完了する場合があります。",
        "새 작업을 중지하고 실행 중인 작업의 취소를 요청합니다. 진행 중인 모델 호출은 완료될 수 있습니다.",
        "Detiene el trabajo nuevo y solicita cancelar las tareas en curso. Las llamadas al modelo en curso podrían finalizar."
    ],
    "cancel" => [
        "取消",
        "取消",
        "キャンセル",
        "취소",
        "cancelar"
    ],
    "resume" => [
        "恢复",
        "恢復",
        "再開",
        "재개",
        "reanudar"
    ],
    "use /pipeline ID, /pipeline start FILE, /pipeline resume ID, /pipeline cancel ID or /pipeline read ID STAGE NAME" => [
        "用法 /pipeline ID、/pipeline start FILE、/pipeline resume ID、/pipeline cancel ID 或 /pipeline read ID STAGE NAME",
        "用法 /pipeline ID、/pipeline start FILE、/pipeline resume ID、/pipeline cancel ID 或 /pipeline read ID STAGE NAME",
        "/pipeline ID、/pipeline start FILE、/pipeline resume ID、/pipeline cancel ID または /pipeline read ID STAGE NAME を使用してください",
        "/pipeline ID, /pipeline start FILE, /pipeline resume ID, /pipeline cancel ID 또는 /pipeline read ID STAGE NAME 사용",
        "Usa /pipeline ID, /pipeline start FILE, /pipeline resume ID, /pipeline cancel ID o /pipeline read ID STAGE NAME"
    ],
    "Activity   /   newest first" => [
        "活动   /   最近更新在前",
        "活動   /   最近更新在前",
        "アクティビティ   /   新しい順",
        "활동   /   최신순",
        "Actividad   /   más reciente primero"
    ],
    "assigned" => ["已分配", "已分配", "割り当て済み", "할당됨", "asignado"],
    "accepted" => ["已接收", "已接收", "受付済み", "접수됨", "aceptado"],
    "refused" => ["拒绝启动", "拒絕啟動", "起動拒否", "시작 거부", "inicio rechazado"],
    "worker capacity" => ["可用槽位或负载", "可用槽位或負載", "空きスロットまたは負荷", "빈 슬롯 또는 부하", "capacidad de ejecución"],
    "a voting majority" => ["投票多数", "投票多數", "過半数の応答", "과반수 응답", "mayoría de votos"],
    "compatible worker" => ["兼容的工作节点", "相容的工作節點", "対応ワーカー", "호환 워커", "nodo compatible"],
    "matching worker" => ["符合条件的设备", "符合條件的裝置", "条件を満たす端末", "조건에 맞는 기기", "nodo apto"],
    "valid worker grant" => ["有效的执行授权", "有效的執行授權", "有効な実行許可", "유효한 실행 권한", "permiso de ejecución válido"],
    "required inputs" => ["所需输入", "所需輸入", "必要な入力", "필수 입력", "datos de entrada"],
    "Cluster job" => [
        "集群作业",
        "叢集作業",
        "クラスタージョブ",
        "클러스터 작업",
        "Trabajo de clúster"
    ],
    "Matrix" => [
        "实验矩阵",
        "實驗矩陣",
        "マトリックス",
        "매트릭스",
        "Matriz"
    ],
    "Pipeline" => [
        "流水线",
        "流水線",
        "パイプライン",
        "파이프라인",
        "Flujo"
    ],
    "Task" => [
        "任务",
        "任務",
        "タスク",
        "작업",
        "Tarea"
    ],
    "Direct history unavailable" => [
        "无法查看单个任务历史",
        "無法查看單個任務歷史",
        "直接タスクの履歴を取得できません",
        "직접 작업 기록을 가져올 수 없음",
        "Historial de tareas directas no disponible"
    ],
    "Unavailable" => [
        "不可用",
        "不可用",
        "利用不可",
        "사용 불가",
        "No disponible"
    ],
    "Check /doctor or /route and reopen /activity." => [
        "请查看 /doctor 或 /route，再打开 /activity。",
        "請查看 /doctor 或 /route，再開啟 /activity。",
        "/doctor または /route を確認して /activity を開き直してください。",
        "/doctor 또는 /route 를 확인하고 /activity 를 다시 여세요.",
        "Consulta /doctor o /route y vuelve a abrir /activity."
    ],
    "Activity" => [
        "最近动态",
        "最近動態",
        "アクティビティ",
        "활동",
        "Actividad"
    ],
    "No matching work yet." => [
        "暂无匹配的工作。",
        "暫無匹配的工作。",
        "該当する作業はまだありません。",
        "일치하는 작업이 아직 없습니다.",
        "Todavía no hay trabajos que coincidan."
    ],
    "1 task attempt" => [
        "1 次任务尝试",
        "1 次任務嘗試",
        "タスク試行 1 回",
        "작업 시도 1회",
        "1 intento de tarea"
    ],
    "1 agent call" => [
        "1 次 Agent 调用",
        "1 次 Agent 調用",
        "エージェント呼び出し 1 回",
        "에이전트 호출 1회",
        "1 llamada a un agente"
    ],
    "Native tasks have no sandbox. Retries can use any listed target." => [
        "原生任务无沙箱。重试时可能选择任意列出的目标。",
        "原生任務無沙箱。重試時可能選擇任意列出的目標。",
        "ネイティブタスクにサンドボックスはありません。再試行では一覧のどの対象も使う場合があります。",
        "네이티브 작업에는 샌드박스가 없습니다. 재시도 시 목록의 모든 대상을 사용할 수 있습니다.",
        "Las tareas nativas no tienen aislamiento. Los reintentos pueden usar cualquier destino de la lista."
    ],
    "Agent calls may cost money. Questions, dependency metrics, benchmark measurements and prior answers go to the listed agents." => [
        "调用 Agent 可能产生费用。将向列出的 Agent 发送问题、依赖阶段指标、基准测量值和先前回答。",
        "調用 Agent 可能產生費用。將向列出的 Agent 傳送問題、依賴階段指標、基準測量值和先前回答。",
        "エージェントの呼び出しには料金がかかる場合があります。質問、依存先の指標、ベンチマーク測定値、以前の回答を一覧のエージェントに送ります。",
        "에이전트 호출에는 비용이 들 수 있습니다. 질문, 선행 단계 지표, 벤치마크 측정값, 이전 답변을 표시된 에이전트에 보냅니다.",
        "Las llamadas pueden tener coste. Los agentes indicados reciben las preguntas, métricas de dependencias, mediciones de rendimiento y respuestas previas."
    ],
    "ready" => [
        "就绪",
        "就緒",
        "準備完了",
        "준비됨",
        "lista"
    ],
    "Cancellation requested" => [
        "已请求取消",
        "已請求取消",
        "キャンセル要求済み",
        "취소 요청됨",
        "Cancelación solicitada"
    ],

    // reader
    "reported tokens · partial" => [
        "个已上报的 Token · 部分数据",
        "個已上報的 Token · 部分資料",
        "報告済みトークン · 一部のみ",
        "보고된 토큰 · 일부",
        "tokens informados · parcial"
    ],
    "Design" => [
        "设计",
        "設計",
        "設計",
        "설계",
        "Diseño"
    ],
    "Analysis" => [
        "分析",
        "分析",
        "分析",
        "분석",
        "Análisis"
    ],
    "Thinking…" => [
        "正在处理…",
        "正在處理…",
        "思考中…",
        "생각 중…",
        "Pensando…"
    ],
    "Split" => [
        "分片",
        "分片",
        "分割",
        "나누기",
        "Dividir"
    ],
    "Run on each device" => [
        "每台运行全量",
        "每台執行全量",
        "各デバイスで実行",
        "기기마다 실행",
        "Ejecutar en cada dispositivo"
    ],
    "Awaiting approval   ·   /plan   ·   /dismiss" => [
        "等待批准   ·   /plan   ·   /dismiss",
        "等待批准   ·   /plan   ·   /dismiss",
        "承認待ち   ·   /plan   ·   /dismiss",
        "승인 대기 중   ·   /plan   ·   /dismiss",
        "Pendiente de aprobación   ·   /plan   ·   /dismiss"
    ],
    "Declined   ·   no work started" => [
        "已拒绝   ·   未启动任务",
        "已拒絕   ·   未啟動任務",
        "拒否済み   ·   作業は開始していません",
        "거부됨   ·   시작된 작업 없음",
        "Rechazado   ·   no se inició ningún trabajo"
    ],
    "Complete" => [
        "已完成",
        "已完成",
        "完了",
        "완료",
        "Completado"
    ],
    "Controller stopped" => [
        "控制端已停止",
        "控制端已停止",
        "コントローラー停止",
        "컨트롤러 중지됨",
        "Controlador detenido"
    ],
    "PgUp/PgDn Scroll    Home/End" => [
        "PgUp/PgDn 滚动    Home/End",
        "PgUp/PgDn 滾動    Home/End",
        "PgUp/PgDn スクロール    Home/End",
        "PgUp/PgDn 스크롤    Home/End",
        "PgUp/PgDn Desplazar    Home/End"
    ],
    " › You  " => [
        " › 你  ",
        " › 你  ",
        " › あなた  ",
        " › 나  ",
        " › Tú  "
    ],
    "Findings" => [
        "发现",
        "發現",
        "わかったこと",
        "발견 사항",
        "Hallazgos"
    ],
    "Next steps" => [
        "下一步",
        "下一步",
        "次のステップ",
        "다음 단계",
        "Próximos pasos"
    ],
    "Summary" => [
        "摘要",
        "摘要",
        "概要",
        "요약",
        "Resumen"
    ],
    "↑↓ Scroll    PgUp/PgDn Page    Home/End    Esc Back" => [
        "↑↓ 滚动    PgUp/PgDn 翻页    Home/End    Esc 返回",
        "↑↓ 滾動    PgUp/PgDn 翻頁    Home/End    Esc 返回",
        "↑↓ スクロール    PgUp/PgDn ページ    Home/End    Esc 戻る",
        "↑↓ 스크롤    PgUp/PgDn 페이지    Home/End    Esc 뒤로",
        "↑↓ Desplazar    PgUp/PgDn Página    Home/End    Esc Volver"
    ],

    // render
    "Auto" => [
        "自动",
        "自動",
        "自動",
        "자동",
        "Automático"
    ],
    "Mission   " => [
        "项目   ",
        "專案   ",
        "ミッション   ",
        "미션   ",
        "Misión   "
    ],
    "Ask one agent across your devices" => [
        "一个 Agent 协调多台设备",
        "一個 Agent 協調多台裝置",
        "1 つのエージェントに複数デバイスのことを相談",
        "여러 기기의 일을 한 에이전트와 대화",
        "Un agente para todos tus dispositivos"
    ],
    "Describe a goal or ask about recent results." => [
        "描述目标，或询问最近的结果。",
        "描述目標，或詢問最近的結果。",
        "目標を説明するか、最近の結果について質問してください。",
        "목표를 설명하거나 최근 결과에 대해 물어보세요.",
        "Describe un objetivo o pregunta por resultados recientes."
    ],
    "Review a proposed plan with /plan. Check work with /activity." => [
        "用 /plan 审阅计划，用 /activity 查看进度。",
        "用 /plan 審閱計劃，用 /activity 查看進度。",
        "/plan で提案を確認し、/activity で作業を確認できます。",
        "/plan 으로 제안을 검토하고 /activity 로 작업을 확인하세요.",
        "Revisa la propuesta con /plan y el trabajo con /activity."
    ],
    "Needs review" => [
        "需要审阅",
        "需要審閱",
        "要確認",
        "검토 필요",
        "Requiere revisión"
    ],
    "Paused" => [
        "已暂停",
        "已暫停",
        "一時停止",
        "일시 정지",
        "En pausa"
    ],
    "In progress · last recorded" => [
        "进行中 · 上次记录",
        "進行中 · 上次紀錄",
        "進行中 · 最終記録",
        "진행 중 · 마지막 기록",
        "En curso · último registro"
    ],
    "Running" => [
        "运行中",
        "執行中",
        "実行中",
        "실행 중",
        "En ejecución"
    ],
    "Output   " => [
        "输出   ",
        "輸出   ",
        "出力   ",
        "출력   ",
        "Salida   "
    ],
    "Initial sweep" => [
        "首轮",
        "首輪",
        "初回の走査",
        "첫 탐색",
        "Exploración inicial"
    ],
    "Retest" => [
        "复测",
        "復測",
        "再テスト",
        "재시험",
        "Repetir prueba"
    ],
    "All samples received   ·   keep workers awake" => [
        "已收到所有样本   ·   请保持工作节点唤醒",
        "已收到所有樣本   ·   請保持工作節點喚醒",
        "全サンプル受信済み   ·   ワーカーをスリープさせないでください",
        "모든 샘플 수신   ·   워커가 절전 모드에 들어가지 않게 하세요",
        "Todas las muestras recibidas   ·   mantén activos los nodos"
    ],
    "First stage received   ·   reconnect for selection and retest" => [
        "已收到第一阶段样本   ·   请重新连接以筛选并复测",
        "已收到第一階段樣本   ·   請重新連線以篩選並復測",
        "第 1 段階を受信済み   ·   選択と再テストには再接続してください",
        "첫 단계 수신   ·   선택 및 재시험을 위해 다시 연결하세요",
        "Primera etapa recibida   ·   vuelve a conectarte para seleccionar y repetir"
    ],
    "PER DEVICE" => [
        "每台设备",
        "每台裝置",
        "デバイスごと",
        "기기별",
        "POR DISPOSITIVO"
    ],
    "SHARED QUEUE" => [
        "共享队列",
        "共享隊列",
        "共有キュー",
        "공유 대기열",
        "COLA COMPARTIDA"
    ],
    "Use /resume to schedule the remaining samples." => [
        "输入 /resume 继续调度剩余样本。",
        "輸入 /resume 繼續調度剩餘樣本。",
        "/resume で残りのサンプルをスケジュールしてください。",
        "/resume 으로 남은 샘플을 예약하세요.",
        "Usa /resume para programar las muestras restantes."
    ],
    "   Ask about these results" => [
        "   询问这些结果",
        "   詢問這些結果",
        "   結果について質問",
        "   결과에 대해 질문",
        "   Preguntar por estos resultados"
    ],
    "    Verify result files" => [
        "    校验结果文件",
        "    驗證結果檔案",
        "    結果ファイルを検証",
        "    결과 파일 검증",
        "    Verificar archivos de resultados"
    ],
    "What would you like to run?" => [
        "想运行什么？",
        "想執行什麼？",
        "何を実行しますか？",
        "무엇을 실행할까요?",
        "¿Qué quieres ejecutar?"
    ],
    "Describe a goal to preview a plan, or choose an action." => [
        "描述目标以预览计划，或选择一项操作。",
        "描述目標以預覽計劃，或選擇一項操作。",
        "目標を説明してプランを確認するか、操作を選択してください。",
        "목표를 설명해 계획을 미리 보거나 작업을 선택하세요.",
        "Describe un objetivo para revisar un plan o elige una acción."
    ],
    "Distributed Agent Harness" => [
        "分布式 Agent 平台",
        "分布式 Agent 平台",
        "分散エージェントハーネス",
        "분산 에이전트 하네스",
        "Entorno de agentes distribuidos"
    ],
    "Set up local agents" => [
        "配置本地 Agent",
        "設定本機 Agent",
        "ローカルエージェントを設定",
        "로컬 에이전트 설정",
        "Configurar agentes locales"
    ],
    "One conversation across devices" => [
        "在一个对话中协调设备",
        "在一個對話中協調裝置",
        "1 つの会話で複数のデバイスを操作",
        "하나의 대화로 여러 기기 사용",
        "Una conversación para varios dispositivos"
    ],
    "Connect another device" => [
        "连接另一台设备",
        "連線另一台裝置",
        "別のデバイスを接続",
        "다른 기기 연결",
        "Conectar otro dispositivo"
    ],
    "Start a local worker" => [
        "启动本机工作节点",
        "啟動本機工作節點",
        "ローカルワーカーを起動",
        "로컬 워커 시작",
        "Iniciar un nodo local"
    ],
    "Choose an approved program" => [
        "选择已授权程序",
        "選擇已授權程式",
        "承認済みのプログラムを選択",
        "승인된 프로그램 선택",
        "Elegir un programa aprobado"
    ],
    "Check device connections" => [
        "检查设备连接",
        "檢查裝置連線",
        "デバイスの接続を確認",
        "기기 연결 확인",
        "Comprobar conexiones de los dispositivos"
    ],
    "Try a CPU comparison" => [
        "尝试 CPU 对比实验",
        "嘗試 CPU 對比實驗",
        "CPU 比較を試す",
        "CPU 비교하기",
        "Probar una comparación de CPU"
    ],
    "Connect your agent" => [
        "接入你的 Agent",
        "接入你的 Agent",
        "エージェントを接続",
        "에이전트 연결",
        "Conectar tu agente"
    ],
    "Review model requests and script starts separately." => [
        "模型调用和脚本启动需要分别确认。",
        "模型調用和指令碼啟動需要分別確認。",
        "モデルへの依頼とスクリプトの実行は別々に確認します。",
        "모델 요청과 스크립트 실행은 별도로 검토하세요.",
        "Revisa por separado las solicitudes al modelo y el inicio de scripts."
    ],
    "Mission Control" => [
        "控制面板",
        "控制面板",
        "ミッション管理",
        "미션 관리",
        "Control de misión"
    ],
    "DEVICES" => [
        "设备",
        "裝置",
        "デバイス",
        "기기",
        "DISPOSITIVOS"
    ],
    "online · 1 grant" => [
        "在线 · 1 项授权",
        "上線 · 1 項授權",
        "オンライン · 許可 1 件",
        "온라인 · 권한 1개",
        "en línea · 1 permiso"
    ],
    "PIPELINES  " => [
        "流水线  ",
        "流水線  ",
        "パイプライン  ",
        "파이프라인  ",
        "FLUJOS  "
    ],
    "No work started yet" => [
        "尚未开始",
        "尚未開始",
        "まだ作業を開始していません",
        "아직 시작한 작업이 없습니다",
        "Aún no se inició ningún trabajo"
    ],
    "/activity   Open details" => [
        "/activity   查看详情",
        "/activity   查看詳情",
        "/activity   詳細を開く",
        "/activity   상세 정보 열기",
        "/activity   Abrir detalles"
    ],
    "DIRECT TASK   " => [
        "单个任务   ",
        "單個任務   ",
        "直接タスク   ",
        "직접 작업   ",
        "TAREA DIRECTA   "
    ],
    "CURRENT RUN" => [
        "当前实验",
        "目前實驗",
        "現在の実行",
        "현재 실행",
        "EJECUCIÓN ACTUAL"
    ],
    "MASTER AGENT" => [
        "主 Agent",
        "主 Agent",
        "マスターエージェント",
        "마스터 에이전트",
        "AGENTE PRINCIPAL"
    ],
    "·   unknown" => [
        "·   未知",
        "·   未知",
        "·   不明",
        "·   알 수 없음",
        "·   desconocida"
    ],
    "·   exhausted" => [
        "·   已用完",
        "·   已用完",
        "·   使い切りました",
        "·   소진됨",
        "·   agotada"
    ],
    "·   available" => [
        "·   可用",
        "·   可用",
        "·   利用可",
        "·   사용 가능",
        "·   disponible"
    ],
    "·   no quota data" => [
        "·   暂无额度数据",
        "·   暫無額度資料",
        "·   上限データなし",
        "·   한도 정보 없음",
        "·   sin datos de cuota"
    ],
    "  No matches" => [
        "  未找到匹配项",
        "  未找到匹配項",
        "  一致する項目なし",
        "  일치 항목 없음",
        "  Sin coincidencias"
    ],
    "↑↓ Scroll    Esc Close" => [
        "↑↓ 滚动    Esc 关闭",
        "↑↓ 滾動    Esc 關閉",
        "↑↓ スクロール    Esc 閉じる",
        "↑↓ 스크롤    Esc 닫기",
        "↑↓ Desplazar    Esc Cerrar"
    ],
    "D Device details   ↑↓ Scroll   Esc" => [
        "D 设备详情   ↑↓ 滚动   Esc",
        "D 裝置詳情   ↑↓ 滾動   Esc",
        "D デバイス詳細   ↑↓ スクロール   Esc",
        "D 기기 정보   ↑↓ 스크롤   Esc",
        "D Detalles   ↑↓ Desplazar   Esc"
    ],
    "↑↓ Pick  Enter Review  Esc Close" => [
        "↑↓ 选择  Enter 审阅  Esc 关闭",
        "↑↓ 選擇  Enter 審閱  Esc 關閉",
        "↑↓ 選択  Enter 確認  Esc 閉じる",
        "↑↓ 선택  Enter 검토  Esc 닫기",
        "↑↓ Elegir  Enter Revisar  Esc Cerrar"
    ],
    "   ·   online" => [
        "   ·   在线",
        "   ·   上線",
        "   ·   オンライン",
        "   ·   온라인",
        "   ·   en línea"
    ],
    "   ·   unreachable" => [
        "   ·   无法连接",
        "   ·   無法連線",
        "   ·   到達不可",
        "   ·   연결 불가",
        "   ·   inaccesible"
    ],
    "Fleet" => [
        "设备列表",
        "裝置清單",
        "フリート",
        "플릿",
        "Flota"
    ],
    "Review pairing request" => [
        "审阅配对申请",
        "審閱配對申請",
        "ペアリング申請を確認",
        "페어링 요청 검토",
        "Revisar solicitud de emparejamiento"
    ],
    "Compare the full ID with the device asking to join." => [
        "请与申请加入的设备核对完整 ID。",
        "請與申請加入的裝置核對完整 ID。",
        "参加を申請したデバイスの ID 全文と照合してください。",
        "가입을 요청한 기기의 전체 ID와 대조하세요.",
        "Compara el identificador completo con el del dispositivo solicitante."
    ],
    "Approval lets this device join the fleet. It grants no execution rights." => [
        "批准后该设备可以加入设备组，不会获得执行权限。",
        "批准後該裝置可以加入裝置組，不會獲得執行權限。",
        "承認するとこのデバイスがフリートに参加できます。実行権限は付与されません。",
        "승인하면 이 기기가 플릿에 가입합니다. 실행 권한은 부여되지 않습니다.",
        "La aprobación permite unirse a la flota. No otorga derechos de ejecución."
    ],
    "Y Approve  N Reject  Esc Back" => [
        "Y 批准  N 拒绝  Esc 返回",
        "Y 批准  N 拒絕  Esc 返回",
        "Y 承認  N 拒否  Esc 戻る",
        "Y 승인  N 거부  Esc 뒤로",
        "Y Aprobar  N Rechazar  Esc Volver"
    ],
    "V Results   ↑↓ Scroll   Esc" => [
        "V 结果   ↑↓ 滚动   Esc",
        "V 結果   ↑↓ 滾動   Esc",
        "V 結果   ↑↓ スクロール   Esc",
        "V 결과   ↑↓ 스크롤   Esc",
        "V Resultados   ↑↓ Desplazar   Esc"
    ],
    "Invitation expired. Close this panel and run /pair again." => [
        "邀请已过期。请关闭面板，重新输入 /pair。",
        "邀請已過期。請關閉面板，重新輸入 /pair。",
        "招待の有効期限が切れました。この画面を閉じて /pair を再度実行してください。",
        "초대가 만료됐습니다. 창을 닫고 /pair 를 다시 실행하세요.",
        "La invitación caducó. Cierra este panel y ejecuta /pair de nuevo."
    ],
    "Copying…   Esc Close" => [
        "正在复制…   Esc 关闭",
        "正在複製…   Esc 關閉",
        "コピー中…   Esc 閉じる",
        "복사 중…   Esc 닫기",
        "Copiando…   Esc Cerrar"
    ],
    "C Copy invitation   Esc Close" => [
        "C 复制邀请   Esc 关闭",
        "C 複製邀請   Esc 關閉",
        "C 招待をコピー   Esc 閉じる",
        "C 초대 복사   Esc 닫기",
        "C Copiar invitación   Esc Cerrar"
    ],
    "Copied to clipboard   Esc Close" => [
        "已复制到剪贴板   Esc 关闭",
        "已複製到剪貼簿   Esc 關閉",
        "クリップボードにコピー済み   Esc 閉じる",
        "클립보드에 복사함   Esc 닫기",
        "Copiada al portapapeles   Esc Cerrar"
    ],
    "C Retry copy   Esc Close" => [
        "C 重试复制   Esc 关闭",
        "C 重試複製   Esc 關閉",
        "C コピーを再試行   Esc 閉じる",
        "C 복사 재시도   Esc 닫기",
        "C Reintentar copia   Esc Cerrar"
    ],
    "Single use   ·   valid for 5 minutes" => [
        "仅限一次   ·   5 分钟内有效",
        "僅限一次   ·   5 分鐘內有效",
        "1 回限り   ·   5 分間有効",
        "한 번만 사용   ·   5분간 유효",
        "Un solo uso   ·   válida durante 5 minutos"
    ],
    "Send this invitation privately. Paste it at the other device's empty prompt." => [
        "请私下发送此邀请，粘贴到另一台设备的空输入框。",
        "請私下傳送此邀請，貼上到另一台裝置的空輸入欄。",
        "招待は非公開で送り、相手のデバイスの空の入力欄に貼り付けてください。",
        "초대를 비공개로 보내고 다른 기기의 빈 입력란에 붙여 넣으세요.",
        "Envía esta invitación en privado. Pégala en la línea de entrada vacía del otro dispositivo."
    ],
    "Clipboard unavailable. Use V to select the text manually." => [
        "剪贴板不可用。按 V 显示内容并手动选择。",
        "剪貼簿不可用。按 V 顯示內容並手動選擇。",
        "クリップボードが使えません。V で表示して手動で選択してください。",
        "클립보드를 사용할 수 없습니다. V 키로 표시하고 직접 선택하세요.",
        "Portapapeles no disponible. Pulsa V para seleccionar el texto a mano."
    ],
    "V Hide text   ·   Select only the invitation below." => [
        "V 隐藏内容   ·   请仅选择下方邀请。",
        "V 隱藏內容   ·   請僅選擇下方邀請。",
        "V 非表示   ·   下の招待だけを選択してください。",
        "V 숨기기   ·   아래 초대만 선택하세요.",
        "V Ocultar   ·   Selecciona solo la invitación de abajo."
    ],
    "V Show text   ·   Invitation hidden" => [
        "V 显示内容   ·   邀请已隐藏",
        "V 顯示內容   ·   邀請已隱藏",
        "V 表示   ·   招待は非表示",
        "V 표시   ·   초대 숨김",
        "V Mostrar texto   ·   Invitación oculta"
    ],
    "Check the full device ID before approving in /fleet." => [
        "在 /fleet 批准前请核对完整设备 ID。",
        "在 /fleet 批准前請核對完整裝置 ID。",
        "/fleet で承認する前にデバイス ID 全文を確認してください。",
        "/fleet 에서 승인하기 전에 기기 ID 전체를 확인하세요.",
        "Comprueba el identificador completo antes de aprobar en /fleet."
    ],
    "Request received. Press R to review." => [
        "收到申请。按 R 审阅。",
        "收到申請。按 R 審閱。",
        "申請を受信しました。R で確認してください。",
        "요청을 받았습니다. R 키로 검토하세요.",
        "Solicitud recibida. Pulsa R para revisarla."
    ],
    "↑↓  R Rescan  PgDn  Esc Back" => [
        "↑↓  R 重扫  PgDn  Esc 返回",
        "↑↓  R 重掃  PgDn  Esc 返回",
        "↑↓  R 再スキャン  PgDn  Esc 戻る",
        "↑↓  R 다시 검색  PgDn  Esc 뒤로",
        "↑↓  R Buscar  PgDn  Esc Volver"
    ],
    "↑↓ Pick   Enter Select   R Rescan   Esc Back" => [
        "↑↓ 选择   Enter 确定   R 重扫   Esc 返回",
        "↑↓ 選擇   Enter 確定   R 重掃   Esc 返回",
        "↑↓ 選択   Enter 決定   R 再スキャン   Esc 戻る",
        "↑↓ 이동   Enter 선택   R 다시 검색   Esc 뒤로",
        "↑↓ Elegir   Enter Seleccionar   R Buscar   Esc Volver"
    ],
    "Auto   ·   rank by observed quota and reset time" => [
        "自动   ·   根据已知额度和重置时间排序",
        "自動   ·   根據已知額度和重設時間排序",
        "自動   ·   観測した残量とリセット時刻で順位付け",
        "자동   ·   확인한 한도와 초기화 시각에 따라 정렬",
        "Automático   ·   ordenar por cuota observada y hora de reinicio"
    ],
    "Auto uses Codex or Claude. Select Gemini CLI or OpenCode explicitly." => [
        "自动模式使用 Codex 或 Claude。可手动选择 Gemini CLI 或 OpenCode。",
        "自動模式使用 Codex 或 Claude。可手動選擇 Gemini CLI 或 OpenCode。",
        "自動は Codex または Claude を使います。Gemini CLI と OpenCode は明示的に選択してください。",
        "자동은 Codex 또는 Claude 를 사용합니다. Gemini CLI 와 OpenCode 는 직접 선택하세요.",
        "El modo automático usa Codex o Claude. Elige Gemini CLI u OpenCode explícitamente."
    ],
    "Name @arch/claude in a goal or /analyze for a remote CLI." => [
        "在目标或 /analyze 中写明 @arch/claude 即可指定远程 CLI。",
        "在目標或 /analyze 中寫明 @arch/claude 即可指定遠端 CLI。",
        "リモート CLI には目標または /analyze で @arch/claude と指定してください。",
        "원격 CLI 를 쓰려면 목표 또는 /analyze 에서 @arch/claude 를 지정하세요.",
        "Indica @arch/claude en el objetivo o en /analyze para usar una CLI remota."
    ],
    "/model AGENT ID saves a default. @agent:ID applies to one message." => [
        "/model Agent 模型名 会保存默认值。@agent:模型名 只用于本条消息。",
        "/model Agent 模型名 會儲存預設值。@agent:模型名 只用於本條訊息。",
        "/model AGENT ID で既定値を保存。@agent:ID はメッセージ 1 件に適用。",
        "/model AGENT ID 로 기본값 저장. @agent:ID 는 메시지 한 건에 적용됩니다.",
        "/model AGENT ID guarda la opción predeterminada. @agent:ID se aplica a un mensaje."
    ],
    "Master agent" => [
        "主 Agent",
        "主 Agent",
        "マスターエージェント",
        "마스터 에이전트",
        "Agente principal"
    ],
    "↑↓ Pick   Enter   → Models   Esc" => [
        "↑↓ 选择   Enter   → 模型   Esc",
        "↑↓ 選擇   Enter   → 模型   Esc",
        "↑↓ 選択   Enter   → モデル   Esc",
        "↑↓ 선택   Enter   → 모델   Esc",
        "↑↓ Elegir   Enter   → Modelos   Esc"
    ],
    "↑↓ Pick   Enter Select   → Models   S Setup   Esc" => [
        "↑↓ 选择   Enter 确定   → 模型   S 设置   Esc",
        "↑↓ 選擇   Enter 確定   → 模型   S 設定   Esc",
        "↑↓ 選択   Enter 決定   → モデル   S 設定   Esc",
        "↑↓ 이동   Enter 선택   → 모델   S 설정   Esc",
        "↑↓ Elegir   Enter Seleccionar   → Modelos   S Configurar   Esc"
    ],
    "Y Analyze    Esc Cancel    ↑↓ Scroll" => [
        "Y 分析    Esc 取消    ↑↓ 滚动",
        "Y 分析    Esc 取消    ↑↓ 滾動",
        "Y 分析    Esc キャンセル    ↑↓ スクロール",
        "Y 분석    Esc 취소    ↑↓ 스크롤",
        "Y Analizar    Esc Cancelar    ↑↓ Desplazar"
    ],
    "Y Request plan    Esc Cancel" => [
        "Y 请求计划    Esc 取消",
        "Y 請求計劃    Esc 取消",
        "Y プランを依頼    Esc キャンセル",
        "Y 계획 요청    Esc 취소",
        "Y Pedir plan    Esc Cancelar"
    ],
    "Y Request draft    Esc Cancel" => [
        "Y 请求草稿    Esc 取消",
        "Y 請求草稿    Esc 取消",
        "Y 下書きを依頼    Esc キャンセル",
        "Y 초안 요청    Esc 취소",
        "Y Pedir borrador    Esc Cancelar"
    ],
    "Y Download   Esc Cancel" => [
        "Y 下载   Esc 取消",
        "Y 下載   Esc 取消",
        "Y ダウンロード   Esc キャンセル",
        "Y 다운로드   Esc 취소",
        "Y Descargar   Esc Cancelar"
    ],
    "Y Restart   Esc Cancel" => [
        "Y 重启   Esc 取消",
        "Y 重新啟動   Esc 取消",
        "Y 再起動   Esc キャンセル",
        "Y 다시 시작   Esc 취소",
        "Y Reiniciar   Esc Cancelar"
    ],
    "Y Grant access   Esc Cancel" => [
        "Y 授权   Esc 取消",
        "Y 授權   Esc 取消",
        "Y 許可を付与   Esc キャンセル",
        "Y 권한 부여   Esc 취소",
        "Y Conceder acceso   Esc Cancelar"
    ],
    "Y Revoke access   Esc Cancel" => [
        "Y 撤销授权   Esc 取消",
        "Y 撤銷授權   Esc 取消",
        "Y 許可を取り消す   Esc キャンセル",
        "Y 권한 철회   Esc 취소",
        "Y Revocar acceso   Esc Cancelar"
    ],
    "Y Approve   Esc Cancel" => [
        "Y 批准   Esc 取消",
        "Y 批准   Esc 取消",
        "Y 承認   Esc キャンセル",
        "Y 승인   Esc 취소",
        "Y Aprobar   Esc Cancelar"
    ],
    "Y Decline   Esc Cancel" => [
        "Y 拒绝   Esc 取消",
        "Y 拒絕   Esc 取消",
        "Y 拒否   Esc キャンセル",
        "Y 거부   Esc 취소",
        "Y Rechazar   Esc Cancelar"
    ],
    "Y Share script   Esc Cancel" => [
        "Y 分享脚本   Esc 取消",
        "Y 分享指令碼   Esc 取消",
        "Y スクリプトを共有   Esc キャンセル",
        "Y 스크립트 공유   Esc 취소",
        "Y Compartir script   Esc Cancelar"
    ],
    "Y Confirm    Esc Cancel    ↑↓ Scroll" => [
        "Y 确认    Esc 取消    ↑↓ 滚动",
        "Y 確認    Esc 取消    ↑↓ 滾動",
        "Y 確定    Esc キャンセル    ↑↓ スクロール",
        "Y 확인    Esc 취소    ↑↓ 스크롤",
        "Y Confirmar    Esc Cancelar    ↑↓ Desplazar"
    ],
    "Review plan" => [
        "审阅计划",
        "審閱計劃",
        "プランを確認",
        "계획 검토",
        "Revisar plan"
    ],
    "Y Start   G End   g Top   Esc Cancel" => [
        "Y 启动   G 到底   g 到顶   Esc 取消",
        "Y 啟動   G 到底   g 到頂   Esc 取消",
        "Y 開始   G 末尾   g 先頭   Esc 取消",
        "Y 시작   G 끝   g 처음   Esc 취소",
        "Y Iniciar  G Fin  g Inicio  Esc Salir"
    ],
    "each device" => [
        "每台设备各自运行",
        "每台裝置各自執行",
        "デバイスごと",
        "기기별",
        "en cada dispositivo"
    ],
    "split across devices" => [
        "在设备间分配",
        "在裝置間分配",
        "デバイス間で分割",
        "기기 간 분할",
        "reparto entre dispositivos"
    ],
    "Execution budget   0 model calls   ·   native tasks have no sandbox" => [
        "执行预算   不调用模型   ·   原生任务无沙箱",
        "執行預算   不調用模型   ·   原生任務無沙箱",
        "実行上限   モデル呼び出し 0 回   ·   ネイティブタスクにサンドボックスはありません",
        "실행 예산   모델 호출 0회   ·   네이티브 작업에 샌드박스 없음",
        "Presupuesto   0 llamadas al modelo   ·   tareas nativas sin aislamiento"
    ],
    "all permitted top-level files" => [
        "允许的所有顶层文件",
        "允許的所有頂層檔案",
        "許可された直下の全ファイル",
        "허용된 최상위 파일 전체",
        "todos los archivos permitidos de primer nivel"
    ],
    "no timeout" => [
        "不限时",
        "不限時",
        "時間制限なし",
        "시간 제한 없음",
        "sin límite de tiempo"
    ],
    "Offline queue   ·   wait for all workers to acknowledge before disconnecting." => [
        "离线队列   ·   断开连接前请等待所有工作节点确认收到。",
        "離線隊列   ·   斷開連線前請等待所有工作節點確認收到。",
        "オフラインキュー   ·   切断前に全ワーカーが受領を確認するまでお待ちください。",
        "오프라인 대기열   ·   모든 워커가 수신을 확인한 후 연결을 끊으세요.",
        "Cola sin conexión   ·   espera la confirmación de todos los nodos antes de desconectar."
    ],
    "Pause holds new submissions only. Accepted work continues. Retries and collection need the controller." => [
        "暂停只影响新提交的任务。已接收的工作会继续执行。重试和收集结果需要控制端在线。",
        "暫停只影響新提交的任務。已接收的工作會繼續執行。重試和收集結果需要控制端上線。",
        "一時停止は新規の送信のみを止めます。受け付けた作業は継続します。再試行と収集にはコントローラーが必要です。",
        "일시 정지는 새 제출만 멈춥니다. 수락된 작업은 계속됩니다. 재시도와 수집에는 컨트롤러가 필요합니다.",
        "La pausa detiene nuevos envíos. El trabajo aceptado continúa. El controlador debe estar activo para reintentar y recoger resultados."
    ],
    "Read to end   ↓/End   Esc Back" => [
        "请读到末尾   ↓/End   Esc 返回",
        "請讀到末尾   ↓/End   Esc 返回",
        "最後まで読む  ↓/End  Esc 戻る",
        "끝까지 읽기  ↓/End  Esc 뒤로",
        "Leer hasta el final  ↓/End  Esc"
    ],
    "Read to end   ↓ / PgDn / End    Esc Cancel" => [
        "请读到末尾   ↓ / PgDn / End    Esc 取消",
        "請讀到末尾   ↓ / PgDn / End    Esc 取消",
        "最後まで読む   ↓ / PgDn / End    Esc キャンセル",
        "끝까지 읽기   ↓ / PgDn / End    Esc 취소",
        "Leer hasta el final   ↓ / PgDn / End    Esc Cancelar"
    ],
    "Sundancer   ·   resize to 40 × 14" => [
        "Sundancer   ·   请调至 40 × 14",
        "Sundancer   ·   請調至 40 × 14",
        "Sundancer   ·   40 × 14 に拡大してください",
        "Sundancer   ·   40 × 14로 크기 조정",
        "Sundancer   ·   amplía a 40 × 14"
    ],
    "1 device" => [
        "1 台设备",
        "1 台裝置",
        "デバイス 1 台",
        "기기 1대",
        "1 dispositivo"
    ],
    "Stopping pairing request…" => [
        "正在停止配对申请…",
        "正在停止配對申請…",
        "ペアリング申請を停止中…",
        "페어링 요청 중지 중…",
        "Deteniendo la solicitud de emparejamiento…"
    ],
    "Invitation ready. Finish editing or clear the line with Ctrl+U to view it." => [
        "邀请已就绪。请完成编辑，或用 Ctrl+U 清空输入后查看。",
        "邀請已就緒。請完成編輯，或用 Ctrl+U 清空輸入後查看。",
        "招待の準備ができました。編集を終えるか Ctrl+U で入力を消すと表示されます。",
        "초대가 준비됐습니다. 편집을 마치거나 Ctrl+U 로 입력을 지우면 표시됩니다.",
        "Invitación lista. Termina de editar o limpia la línea con Ctrl+U para verla."
    ],
    "Result ready. Finish editing or clear the line with Ctrl+U to view it." => [
        "结果已就绪。请完成编辑，或用 Ctrl+U 清空输入后查看。",
        "結果已就緒。請完成編輯，或用 Ctrl+U 清空輸入後查看。",
        "結果の準備ができました。編集を終えるか Ctrl+U で入力を消すと表示されます。",
        "결과가 준비됐습니다. 편집을 마치거나 Ctrl+U 로 입력을 지우면 표시됩니다.",
        "Resultado listo. Termina de editar o limpia la línea con Ctrl+U para verlo."
    ],
    "  Shift+Tab Switch  " => [
        "  Shift+Tab 切换  ",
        "  Shift+Tab 切換  ",
        "  Shift+Tab 切り替え  ",
        "  Shift+Tab 전환  ",
        "  Shift+Tab Cambiar  "
    ],
    "Ask your master agent" => [
        "询问主 Agent",
        "詢問主 Agent",
        "マスターエージェントに質問",
        "마스터 에이전트에 질문하기",
        "Pregunta al agente principal"
    ],
    "Ask a question or discuss a goal" => [
        "提问，或和主 Agent 讨论目标",
        "提問，或和主 Agent 討論目標",
        "質問するか目標を相談",
        "질문하거나 목표 논의하기",
        "Pregunta o comenta un objetivo"
    ],
    "Ask about this run’s results" => [
        "询问本次实验的结果",
        "詢問本次實驗的結果",
        "この実行の結果について質問",
        "이 실행 결과에 질문하기",
        "Pregunta por los resultados de esta ejecución"
    ],
    "Ask with the last answer" => [
        "带上次回答追问",
        "帶上次回答追問",
        "前の回答を添えて質問",
        "이전 답변과 함께 질문하기",
        "Pregunta con la última respuesta"
    ],
    "Ask with the last answer as context" => [
        "用上次回答作为上下文追问",
        "用上次回答作為上下文追問",
        "前の回答を背景情報として質問",
        "이전 답변을 맥락으로 질문하기",
        "Pregunta usando la última respuesta como contexto"
    ],
    "Describe or refine your plan" => [
        "描述或调整方案",
        "描述或調整方案",
        "プランを説明または修正",
        "계획 설명 또는 수정",
        "Describe o ajusta el plan"
    ],
    "Describe a goal" => [
        "描述目标",
        "描述目標",
        "目標を説明",
        "목표 설명",
        "Describe un objetivo"
    ],
    "Describe a goal or press ↓ for actions" => [
        "描述目标，或按 ↓ 选择操作",
        "描述目標，或按 ↓ 選擇操作",
        "目標を説明するか ↓ で操作を選択",
        "목표를 설명하거나 ↓ 키로 작업 선택",
        "Describe un objetivo o pulsa ↓ para ver acciones"
    ],
    "Enter Submit   Tab Complete   Esc Close" => [
        "Enter 提交   Tab 补全   Esc 关闭",
        "Enter 提交   Tab 補全   Esc 關閉",
        "Enter 送信   Tab 補完   Esc 閉じる",
        "Enter 제출   Tab 완성   Esc 닫기",
        "Enter Enviar   Tab Completar   Esc Cerrar"
    ],
    "↑↓ Select   Enter/Tab   Esc Close" => [
        "↑↓ 选择   Enter/Tab   Esc 关闭",
        "↑↓ 選擇   Enter/Tab   Esc 關閉",
        "↑↓ 選択   Enter/Tab   Esc 閉じる",
        "↑↓ 선택   Enter/Tab   Esc 닫기",
        "↑↓ Elegir   Enter/Tab   Esc Cerrar"
    ],
    "Enter Continue   Ctrl+U Clear" => [
        "Enter 继续   Ctrl+U 清空",
        "Enter 繼續   Ctrl+U 清空",
        "Enter 続行   Ctrl+U 消去",
        "Enter 계속   Ctrl+U 지우기",
        "Enter Continuar   Ctrl+U Borrar"
    ],
    "Enter Continue   Ctrl+U Clear   Tab Panel   Ctrl+C×2 Exit" => [
        "Enter 继续   Ctrl+U 清空   Tab 面板   Ctrl+C×2 退出",
        "Enter 繼續   Ctrl+U 清空   Tab 面板   Ctrl+C×2 離開",
        "Enter 続行   Ctrl+U 消去   Tab パネル   Ctrl+C×2 終了",
        "Enter 계속   Ctrl+U 지우기   Tab 패널   Ctrl+C×2 종료",
        "Enter Continuar   Ctrl+U Borrar   Tab Panel   Ctrl+C×2 Salir"
    ],
    "↑ Edit failed command   / Menu" => [
        "↑ 编辑失败的命令   / 菜单",
        "↑ 編輯失敗的命令   / 菜單",
        "↑ 失敗したコマンドを編集   / メニュー",
        "↑ 실패한 명령 편집   / 메뉴",
        "↑ Editar comando fallido   / Menú"
    ],
    "Tab Chat   ↓ Actions   / Menu" => [
        "Tab 对话   ↓ 操作   / 菜单",
        "Tab 對話   ↓ 操作   / 菜單",
        "Tab チャット   ↓ 操作   / メニュー",
        "Tab 대화   ↓ 작업   / 메뉴",
        "Tab Chat   ↓ Acciones   / Menú"
    ],
    "↓ Actions   Tab Panel   / Menu" => [
        "↓ 操作   Tab 面板   / 菜单",
        "↓ 操作   Tab 面板   / 菜單",
        "↓ 操作   Tab パネル   / メニュー",
        "↓ 작업   Tab 패널   / 메뉴",
        "↓ Acciones   Tab Panel   / Menú"
    ],
    "Tab Chat   ↓ Actions   / Commands   @ Mention   Ctrl+C×2 Exit" => [
        "Tab 对话   ↓ 操作   / 命令   @ 引用   Ctrl+C×2 退出",
        "Tab 對話   ↓ 操作   / 命令   @ 引用   Ctrl+C×2 離開",
        "Tab チャット   ↓ 操作   / コマンド   @ メンション   Ctrl+C×2 終了",
        "Tab 대화   ↓ 작업   / 명령   @ 멘션   Ctrl+C×2 종료",
        "Tab Chat   ↓ Acciones   / Comandos   @ Mención   Ctrl+C×2 Salir"
    ],
    "↓ Actions   Tab Hide panel   / Commands   @ Mention   Ctrl+C×2 Exit" => [
        "↓ 操作   Tab 隐藏面板   / 命令   @ 引用   Ctrl+C×2 退出",
        "↓ 操作   Tab 隱藏面板   / 命令   @ 引用   Ctrl+C×2 離開",
        "↓ 操作   Tab パネルを隠す   / コマンド   @ メンション   Ctrl+C×2 終了",
        "↓ 작업   Tab 패널 숨기기   / 명령   @ 멘션   Ctrl+C×2 종료",
        "↓ Acciones   Tab Ocultar panel   / Comandos   @ Mención   Ctrl+C×2 Salir"
    ],
    "↓ Actions   Tab Panel   / Commands   @ Mention   Ctrl+C×2 Exit" => [
        "↓ 操作   Tab 面板   / 命令   @ 引用   Ctrl+C×2 退出",
        "↓ 操作   Tab 面板   / 命令   @ 引用   Ctrl+C×2 離開",
        "↓ 操作   Tab パネル   / コマンド   @ メンション   Ctrl+C×2 終了",
        "↓ 작업   Tab 패널   / 명령   @ 멘션   Ctrl+C×2 종료",
        "↓ Acciones   Tab Panel   / Comandos   @ Mención   Ctrl+C×2 Salir"
    ],

    // request
    "Script (.py .sh .bash .js .rb)" => [
        "脚本 (.py .sh .bash .js .rb)",
        "指令碼 (.py .sh .bash .js .rb)",
        "スクリプト (.py .sh .bash .js .rb)",
        "스크립트 (.py .sh .bash .js .rb)",
        "Script (.py .sh .bash .js .rb)"
    ],
    "Output names" => [
        "输出文件名",
        "輸出檔案名",
        "出力ファイル名",
        "출력 이름",
        "Nombres de salida"
    ],
    "Arguments (optional)" => [
        "参数（可选）",
        "參數（可選）",
        "引数（任意）",
        "인수(선택)",
        "Argumentos (opcional)"
    ],
    "Timeout in seconds" => [
        "超时秒数",
        "逾時秒數",
        "タイムアウト（秒）",
        "제한 시간(초)",
        "Tiempo límite en segundos"
    ],
    "Use a local file path. Separate names and literal arguments with spaces. Quote values containing spaces." => [
        "请输入本地文件路径。文件名和参数用空格分隔，含空格的值请加引号。",
        "請輸入本機檔案路徑。檔案名和參數用空格分隔，含空格的值請加引號。",
        "ローカルファイルのパスを指定してください。名前と引数は空白で区切り、空白を含む値は引用符で囲みます。",
        "로컬 파일 경로를 사용하세요. 이름과 인수는 공백으로 구분하고 공백이 있는 값은 따옴표로 감싸세요.",
        "Usa una ruta local. Separa los nombres y argumentos literales con espacios. Entrecomilla los valores que contengan espacios."
    ],
    "Review the exact source and permissions before sending. No model calls." => [
        "发送前请核对完整源码和权限。本操作不调用模型。",
        "傳送前請核對完整原始碼和權限。本操作不調用模型。",
        "送信前にソースの全文と許可を確認してください。モデル呼び出しはありません。",
        "보내기 전에 정확한 소스와 권한을 검토하세요. 모델을 호출하지 않습니다.",
        "Revisa el código exacto y los permisos antes de enviar. No se llama al modelo."
    ],
    "Tab Next   Enter Review   Esc" => [
        "Tab 下一项   Enter 审阅   Esc",
        "Tab 下一項   Enter 審閱   Esc",
        "Tab 次へ   Enter 確認   Esc",
        "Tab 다음   Enter 검토   Esc",
        "Tab Siguiente   Enter Revisar   Esc"
    ],
    "↑↓ Field   Ctrl+U Clear   Enter Review   Esc" => [
        "↑↓ 选择   Ctrl+U 清空   Enter 审阅   Esc",
        "↑↓ 選擇   Ctrl+U 清空   Enter 審閱   Esc",
        "↑↓ 項目   Ctrl+U 消去   Enter 確認   Esc",
        "↑↓ 필드   Ctrl+U 지우기   Enter 검토   Esc",
        "↑↓ Campo   Ctrl+U Borrar   Enter Revisar   Esc"
    ],
    "Use one line without invitations or control characters." => [
        "请输入单行内容，不含邀请或控制字符。",
        "請輸入單行內容，不含邀請或控制字元。",
        "招待や制御文字を含めず 1 行で入力してください。",
        "초대와 제어 문자 없이 한 줄로 입력하세요.",
        "Usa una línea sin invitaciones ni caracteres de control."
    ],
    "remove private invitations" => [
        "请移除私密邀请",
        "請移除私密邀請",
        "非公開の招待を削除してください",
        "비공개 초대를 제거하세요",
        "elimina las invitaciones privadas"
    ],
    "choose a .py, .sh, .bash, .js or .rb file" => [
        "请选择 .py、.sh、.bash、.js 或 .rb 文件",
        "請選擇 .py、.sh、.bash、.js 或 .rb 檔案",
        ".py、.sh、.bash、.js、.rb のいずれかを選択してください",
        ".py, .sh, .bash, .js 또는 .rb 파일을 선택하세요",
        "elige un archivo .py, .sh, .bash, .js o .rb"
    ],
    "unclosed quote in outputs" => [
        "输出文件名中的引号未闭合",
        "輸出檔案名中的引號未閉合",
        "出力名の引用符が閉じていません",
        "출력 이름의 따옴표가 닫히지 않았습니다",
        "falta cerrar las comillas en las salidas"
    ],
    "name 1 to 16 expected output files" => [
        "请填写 1 至 16 个预期输出文件名",
        "請填寫 1 至 16 個預期輸出檔案名",
        "期待する出力ファイル名を 1～16 個指定してください",
        "예상 출력 파일 이름을 1~16개 지정하세요",
        "indica de 1 a 16 nombres de archivo de salida"
    ],
    "unclosed quote in arguments" => [
        "参数中的引号未闭合",
        "參數中的引號未閉合",
        "引数の引用符が閉じていません",
        "인수의 따옴표가 닫히지 않았습니다",
        "falta cerrar las comillas en los argumentos"
    ],
    "choose a timeout in seconds" => [
        "请填写超时秒数",
        "請填寫逾時秒數",
        "タイムアウトを秒単位で指定してください",
        "제한 시간을 초 단위로 선택하세요",
        "elige un tiempo límite en segundos"
    ],
    "timeout must be 1–86400 seconds" => [
        "超时应在 1 至 86400 秒之间",
        "逾時應在 1 至 86400 秒之間",
        "タイムアウトは 1～86400 秒です",
        "제한 시간은 1~86400초여야 합니다",
        "el tiempo límite debe ser de 1 a 86400 segundos"
    ],
    "choose a regular source file" => [
        "请选择普通脚本文件",
        "請選擇普通指令碼檔案",
        "通常のソースファイルを選択してください",
        "일반 소스 파일을 선택하세요",
        "elige un archivo de código normal"
    ],
    "update the worker to support this script request" => [
        "请更新工作节点以支持此脚本申请",
        "請更新工作節點以支援此指令碼申請",
        "このスクリプト申請を使うにはワーカーを更新してください",
        "이 스크립트 요청을 지원하도록 워커를 업데이트하세요",
        "actualiza el nodo para admitir esta solicitud de script"
    ],
    "interpreter unavailable on this device" => [
        "此设备上没有可用的解释器",
        "此裝置上沒有可用的解釋器",
        "このデバイスでインタープリターを利用できません",
        "이 기기에서 인터프리터를 사용할 수 없습니다",
        "intérprete no disponible en este dispositivo"
    ],
    "Continue in mission chat after approval. Starting still requires confirmation." => [
        "获批后回到项目对话，仍需单独确认才能启动。",
        "獲批後回到專案對話，仍需單獨確認才能啟動。",
        "承認後にミッションチャットで続けてください。開始時にもう一度確認します。",
        "승인 후 미션 대화에서 계속하세요. 시작할 때 다시 확인합니다.",
        "Continúa en el chat de la misión tras la aprobación. El inicio requiere otra confirmación."
    ],
    "Request access   /   choose a device" => [
        "申请授权   /   选择设备",
        "申請授權   /   選擇裝置",
        "アクセスを申請   /   デバイスを選択",
        "접근 권한 요청   /   기기 선택",
        "Solicitar acceso   /   elegir dispositivo"
    ],

    // setup
    "Missing" => [
        "未安装",
        "未安裝",
        "見つかりません",
        "없음",
        "No encontrado"
    ],
    "Custom CLI" => [
        "自定义 CLI",
        "自訂 CLI",
        "カスタム CLI",
        "사용자 지정 CLI",
        "CLI personalizada"
    ],
    "Found" => [
        "已检测到",
        "已檢測到",
        "検出済み",
        "발견됨",
        "Detectado"
    ],
    "Checking…" => [
        "正在检查…",
        "正在檢查…",
        "確認中…",
        "확인 중…",
        "Comprobando…"
    ],
    "Signed in" => [
        "已登录",
        "已登入",
        "ログイン済み",
        "로그인됨",
        "Sesión iniciada"
    ],
    "Sign in" => [
        "请登录",
        "請登入",
        "ログイン",
        "로그인",
        "Iniciar sesión"
    ],
    "Check login" => [
        "检查登录状态",
        "檢查登入狀態",
        "ログインを確認",
        "로그인 확인",
        "Comprobar sesión"
    ],
    "Check failed" => [
        "检查失败",
        "檢查失敗",
        "確認失敗",
        "확인 실패",
        "Falló la comprobación"
    ],
    "Install" => [
        "安装",
        "安裝",
        "インストール",
        "설치",
        "Instalar"
    ],
    "This downloads and installs software globally using your package manager. Package scripts may run." => [
        "将使用包管理器下载并全局安装软件。安装过程中可能运行包内脚本。",
        "將使用包管理器下載並全局安裝軟體。安裝過程中可能執行包內指令碼。",
        "パッケージマネージャーを使ってソフトウェアをダウンロードし、グローバルにインストールします。パッケージのスクリプトが実行される場合があります。",
        "패키지 관리자로 소프트웨어를 내려받아 전역 설치합니다. 패키지 스크립트가 실행될 수 있습니다.",
        "El gestor de paquetes descargará e instalará el software de forma global. Puede ejecutar scripts del paquete."
    ],
    "Y Install   Esc Back" => [
        "Y 安装   Esc 返回",
        "Y 安裝   Esc 返回",
        "Y インストール   Esc 戻る",
        "Y 설치   Esc 뒤로",
        "Y Instalar   Esc Volver"
    ],
    "Sign in to" => [
        "登录",
        "登入",
        "ログイン先",
        "로그인 대상",
        "Iniciar sesión en"
    ],
    "This opens the agent's own login flow in your terminal or browser. Enter credentials only there." => [
        "将在终端或浏览器中打开 Agent 自己的登录流程。请只在那里输入凭据。",
        "將在終端機或瀏覽器中開啟 Agent 自己的登入流程。請只在那裡輸入憑證。",
        "エージェントのログイン画面をターミナルまたはブラウザーで開きます。認証情報はそこでのみ入力してください。",
        "터미널 또는 브라우저에서 에이전트의 로그인 화면을 엽니다. 인증 정보는 그곳에만 입력하세요.",
        "Abre el inicio de sesión del agente en la terminal o el navegador. Introduce tus credenciales solo allí."
    ],
    "Y Sign in   Esc Back" => [
        "Y 登录   Esc 返回",
        "Y 登入   Esc 返回",
        "Y ログイン   Esc 戻る",
        "Y 로그인   Esc 뒤로",
        "Y Iniciar sesión   Esc Volver"
    ],
    "Only on this device. No model request or task will be sent." => [
        "只在本机操作。不会发送模型请求或任务。",
        "只在本機操作。不會傳送模型請求或任務。",
        "このデバイスのみ。モデルへの依頼やタスクは送信しません。",
        "이 기기에서만 진행합니다. 모델 요청이나 작업을 보내지 않습니다.",
        "Solo en este dispositivo. No se envían solicitudes al modelo ni tareas."
    ],
    "Checking versions and sign-in status…" => [
        "正在检查版本和登录状态…",
        "正在檢查版本和登入狀態…",
        "バージョンとログイン状態を確認中…",
        "버전과 로그인 상태 확인 중…",
        "Comprobando versiones e inicio de sesión…"
    ],
    "Enter   Use as default" => [
        "Enter   设为默认",
        "Enter   設為預設",
        "Enter   既定に設定",
        "Enter   기본값으로 설정",
        "Enter   Usar de forma predeterminada"
    ],
    "Enter   Review sign-in" => [
        "Enter   审阅登录操作",
        "Enter   審閱登入操作",
        "Enter   ログインを確認",
        "Enter   로그인 검토",
        "Enter   Revisar el inicio de sesión"
    ],
    "Install npm with Node.js, then restart Sundancer. Or install the CLI yourself." => [
        "请随 Node.js 安装 npm，然后重新启动 Sundancer。也可以自行安装 CLI。",
        "請隨 Node.js 安裝 npm，然後重新啟動 Sundancer。也可以自行安裝 CLI。",
        "Node.js と npm をインストールして Sundancer を再起動するか、CLI を手動でインストールしてください。",
        "Node.js와 npm을 설치한 후 Sundancer를 다시 시작하거나 CLI를 직접 설치하세요.",
        "Instala npm con Node.js y reinicia Sundancer, o instala la CLI manualmente."
    ],
    "I Full   O Read-only   U Remove" => [
        "I 完整   O 只读   U 移除",
        "I 完整   O 只讀   U 移除",
        "I フル   O 読み取り専用   U 削除",
        "I 전체   O 읽기 전용   U 제거",
        "I Completa   O Solo lectura   U Quitar"
    ],
    "I   Install Skill + MCP (full)   O   Read-only MCP   U   Remove" => [
        "I   安装 Skill + MCP（完整）   O   只读 MCP   U   移除",
        "I   安裝 Skill + MCP（完整）   O   只讀 MCP   U   移除",
        "I   Skill と MCP をインストール（フル）   O   読み取り専用 MCP   U   削除",
        "I   Skill + MCP 전체 설치   O   읽기 전용 MCP   U   제거",
        "I   Instalar Skill + MCP completo   O   MCP de solo lectura   U   Quitar"
    ],
    "Agents are optional. Local tasks work without either CLI." => [
        "Agent 为可选项。未安装这两个 CLI 时也可以运行本地任务。",
        "Agent 為可選項。未安裝這兩個 CLI 時也可以執行本機任務。",
        "エージェントは任意です。CLI がなくてもローカルタスクを実行できます。",
        "에이전트는 선택 사항입니다. CLI 없이도 로컬 작업을 실행할 수 있습니다.",
        "Los agentes son opcionales. Las tareas locales funcionan sin sus CLI."
    ],
    "Login and quota are separate. See /usage for reported limits." => [
        "登录状态和额度独立显示。用 /usage 查看已上报的额度。",
        "登入狀態和額度獨立顯示。用 /usage 查看已上報的額度。",
        "ログインと使用上限は別です。報告された上限は /usage で確認できます。",
        "로그인 상태와 한도는 별개입니다. /usage 에서 보고된 한도를 확인하세요.",
        "La sesión y la cuota son independientes. Consulta los límites informados con /usage."
    ],
    "finish the current request before setup" => [
        "请先等待当前请求完成，再打开设置",
        "請先等待目前請求完成，再開啟設定",
        "設定前に現在の依頼を完了してください",
        "현재 요청을 마친 후 설정하세요",
        "termina la solicitud actual antes de configurar"
    ],
    "Installed. Review sign-in separately." => [
        "已安装。请另行确认登录。",
        "已安裝。請另行確認登入。",
        "インストール済み。ログインは別途確認してください。",
        "설치했습니다. 로그인은 별도로 검토하세요.",
        "Instalado. Revisa el inicio de sesión por separado."
    ],
    "Installed, but not on PATH. Restart from a new shell." => [
        "已安装，但未加入 PATH。请从新终端启动。",
        "已安裝，但未加入 PATH。請從新終端機啟動。",
        "インストール済みですが PATH にありません。新しいシェルで再起動してください。",
        "설치됐지만 PATH 에 없습니다. 새 셸에서 다시 시작하세요.",
        "Instalado, pero fuera de PATH. Reinicia desde una terminal nueva."
    ],
    "Login command finished." => [
        "登录命令已结束。",
        "登入命令已結束。",
        "ログインコマンドが終了しました。",
        "로그인 명령을 마쳤습니다.",
        "El comando de inicio de sesión terminó."
    ],
    "Command failed or cancelled. Check terminal output and retry." => [
        "命令失败或已取消。请检查终端输出后重试。",
        "命令失敗或已取消。請檢查終端機輸出後重試。",
        "コマンドに失敗したかキャンセルされました。端末の出力を確認して再試行してください。",
        "명령이 실패했거나 취소됐습니다. 터미널 출력을 확인하고 다시 시도하세요.",
        "El comando falló o se canceló. Revisa la salida de la terminal y vuelve a intentarlo."
    ],
    "Command changed. Review it again." => [
        "命令已变更。请重新审阅。",
        "命令已變更。請重新審閱。",
        "コマンドが変わりました。再度確認してください。",
        "명령이 바뀌었습니다. 다시 검토하세요.",
        "El comando cambió. Revísalo de nuevo."
    ],

    // share
    "Checking script request…" => [
        "正在检查脚本申请…",
        "正在檢查指令碼申請…",
        "スクリプト申請を確認中…",
        "스크립트 요청 확인 중…",
        "Comprobando la solicitud de script…"
    ],
    "Checking device connections…" => [
        "正在检查设备连接…",
        "正在檢查裝置連線…",
        "デバイスの接続を確認中…",
        "기기 연결 확인 중…",
        "Comprobando conexiones de dispositivos…"
    ],
    "Checking the script and selected workers…" => [
        "正在检查脚本和所选工作节点…",
        "正在檢查指令碼和所選工作節點…",
        "スクリプトと選択したワーカーを確認中…",
        "스크립트와 선택한 워커 확인 중…",
        "Comprobando el script y los nodos elegidos…"
    ],
    "Sharing the reviewed source…" => [
        "正在分享已审阅的源码…",
        "正在分享已審閱的原始碼…",
        "確認済みのソースを共有中…",
        "검토한 소스 공유 중…",
        "Compartiendo el código revisado…"
    ],
    "Checking approvals…" => [
        "正在检查批准状态…",
        "正在檢查批准狀態…",
        "承認を確認中…",
        "승인 확인 중…",
        "Consultando aprobaciones…"
    ],
    "Saving this decision…" => [
        "正在保存审批结果…",
        "正在儲存審批結果…",
        "判断を保存中…",
        "결정 저장 중…",
        "Guardando la decisión…"
    ],
    "unclosed quote in /send" => [
        "/send 中的引号未闭合",
        "/send 中的引號未閉合",
        "/send の引用符が閉じていません",
        "/send 따옴표가 닫히지 않았습니다",
        "falta cerrar las comillas en /send"
    ],
    "choose one repeat count" => [
        "只需指定一个重复次数",
        "只需指定一個重復次數",
        "繰り返し回数は 1 つだけ指定してください",
        "반복 횟수를 한 개만 지정하세요",
        "indica un solo número de repeticiones"
    ],
    "use x2 for two repeats" => [
        "重复两次请用 x2",
        "重復兩次請用 x2",
        "2 回繰り返すには x2 を使用してください",
        "두 번 반복하려면 x2 를 사용하세요",
        "usa x2 para dos repeticiones"
    ],
    "name at least one target such as @arch" => [
        "请指定至少一个目标，例如 @arch",
        "請指定至少一個目標，例如 @arch",
        "@arch などの対象を 1 つ以上指定してください",
        "@arch 같은 대상을 하나 이상 지정하세요",
        "indica al menos un destino, como @arch"
    ],
    "choose --script or --draft" => [
        "请选择 --script 或 --draft",
        "請選擇 --script 或 --draft",
        "--script または --draft を選択してください",
        "--script 또는 --draft 를 선택하세요",
        "elige --script o --draft"
    ],
    "set --language sh, python, bash, javascript or ruby" => [
        "请设置 --language sh、python、bash、javascript 或 ruby",
        "請設定 --language sh、python、bash、javascript 或 ruby",
        "--language に sh、python、bash、javascript、ruby のいずれかを指定してください",
        "--language 에 sh, python, bash, javascript 또는 ruby 를 지정하세요",
        "configura --language como sh, python, bash, javascript o ruby"
    ],
    "End of source" => [
        "源码结束",
        "原始碼結束",
        "ソースの末尾",
        "소스 끝",
        "Fin del código"
    ],
    "1 sample per device" => [
        "每台设备 1 个样本",
        "每台裝置 1 個樣本",
        "各デバイスに 1 サンプル",
        "기기당 샘플 1개",
        "1 muestra por dispositivo"
    ],
    "1 attempt per device" => [
        "每台设备最多尝试 1 次",
        "每台裝置最多嘗試 1 次",
        "各デバイスで 1 回試行",
        "기기당 시도 1회",
        "1 intento por dispositivo"
    ],
    "Confirm to grant local permission. Starting the job requires a separate decision." => [
        "确认后授予本机执行权限，启动仍需单独确认。",
        "確認後授予本機執行權限，啟動仍需單獨確認。",
        "確定するとローカルの許可が付与されます。ジョブの開始には別の確認が必要です。",
        "확인하면 로컬 권한을 부여합니다. 작업 시작은 별도로 확인해야 합니다.",
        "Confirma para conceder el permiso local. El inicio del trabajo requiere otra decisión."
    ],
    "Send the source and limits for approval. No job or further model call starts here." => [
        "将源码和限制发送给对方独立审批。此操作不会启动作业或再次调用模型。",
        "將原始碼和限制傳送給對方獨立審批。此操作不會啟動作業或再次調用模型。",
        "ソースと制限を承認依頼として送ります。ここではジョブの開始や追加のモデル呼び出しは行いません。",
        "소스와 제한을 보내 승인을 요청합니다. 작업 시작이나 추가 모델 호출은 없습니다.",
        "Envía el código y los límites para su aprobación. No inicia trabajos ni llamadas adicionales al modelo."
    ],
    "Each worker chooses the runtime. Native scripts run without a sandbox." => [
        "由各工作节点选择运行环境。原生脚本无沙箱。",
        "由各工作節點選擇執行環境。原生指令碼無沙箱。",
        "ランタイムは各ワーカーが選びます。ネイティブスクリプトはサンドボックスなしで実行されます。",
        "각 워커가 런타임을 선택합니다. 네이티브 스크립트는 샌드박스 없이 실행됩니다.",
        "Cada nodo elige el entorno. Los scripts nativos se ejecutan sin aislamiento."
    ],
    "Review access request" => [
        "审阅授权申请",
        "審閱授權申請",
        "アクセス申請を確認",
        "접근 요청 검토",
        "Revisar solicitud de acceso"
    ],
    "Review experiment" => [
        "审阅实验",
        "審閱實驗",
        "実験を確認",
        "실험 검토",
        "Revisar experimento"
    ],
    "choose 1 to 16 targets" => [
        "请选择 1 至 16 个目标",
        "請選擇 1 至 16 個目標",
        "対象を 1～16 個選択してください",
        "대상을 1~16개 선택하세요",
        "elige entre 1 y 16 destinos"
    ],
    "Local worker unavailable. Use /node here, then try again." => [
        "本机工作节点不可用。请在此处输入 /node 后重试。",
        "本機工作節點不可用。請在此處輸入 /node 後重試。",
        "ローカルワーカーが利用できません。ここで /node を使ってから再試行してください。",
        "로컬 워커를 사용할 수 없습니다. 여기서 /node 를 실행하고 다시 시도하세요.",
        "Nodo local no disponible. Usa /node aquí y vuelve a intentarlo."
    ],
    "Checks connections and available programs without running a script or calling a model." => [
        "检查连接和可用程序，不运行脚本或调用模型。",
        "檢查連線和可用程式，不執行指令碼或調用模型。",
        "スクリプトを実行せず、モデルも呼び出さずに、接続と利用可能なプログラムを確認します。",
        "스크립트 실행이나 모델 호출 없이 연결과 사용 가능한 프로그램을 확인합니다.",
        "Comprueba conexiones y programas disponibles sin ejecutar scripts ni llamar a modelos."
    ],
    "  Upgrade this worker before sending scripts or offline queues." => [
        "  发送脚本或离线队列前请升级此工作节点。",
        "  傳送指令碼或離線隊列前請升級此工作節點。",
        "  スクリプトやオフラインキューを送る前にこのワーカーを更新してください。",
        "  스크립트나 오프라인 대기열을 보내기 전에 이 워커를 업데이트하세요.",
        "  Actualiza este nodo antes de enviar scripts o colas sin conexión."
    ],
    "  Use /node to start this worker." => [
        "  用 /node 启动此工作节点。",
        "  用 /node 啟動此工作節點。",
        "  /node でこのワーカーを起動してください。",
        "  /node 로 이 워커를 시작하세요.",
        "  Usa /node para iniciar este nodo."
    ],
    "Use /start to try the CPU comparison or /grants for approved scripts." => [
        "用 /start 尝试 CPU 对比实验，或用 /grants 查看已批准脚本。",
        "用 /start 嘗試 CPU 對比實驗，或用 /grants 查看已批准指令碼。",
        "/start で CPU を比較し、/grants で承認済みのスクリプトを確認できます。",
        "/start 로 CPU를 비교하거나 /grants 로 승인된 스크립트를 확인하세요.",
        "Usa /start para comparar CPU o /grants para ver scripts aprobados."
    ],
    "All partitions approved   ·   /plan to review startup" => [
        "全部分片已授权   ·   用 /plan 审阅启动计划",
        "全部分片已授權   ·   用 /plan 審閱啟動計劃",
        "全区画が承認済み   ·   /plan で開始を確認",
        "모든 파티션 승인됨   ·   /plan 으로 시작 검토",
        "Todas las particiones aprobadas   ·   /plan para revisar el inicio"
    ],
    "Every target approved the same source. No further model calls." => [
        "所有目标均已批准相同源码。不会再次调用模型。",
        "所有目標均已批准相同原始碼。不會再次調用模型。",
        "全対象で同じソースが承認されました。追加のモデル呼び出しはありません。",
        "모든 대상이 동일한 소스를 승인했습니다. 추가 모델 호출은 없습니다.",
        "Todos los destinos aprobaron el mismo código. No habrá más llamadas al modelo."
    ],
    "choose devices, for example /start @local @arch" => [
        "请选择设备，例如 /start @local @arch",
        "請選擇裝置，例如 /start @local @arch",
        "/start @local @arch のようにデバイスを選択してください",
        "기기를 선택하세요. 예시 /start @local @arch",
        "elige dispositivos, por ejemplo /start @local @arch"
    ],
    "select a request from /inbox" => [
        "请从 /inbox 中选择申请",
        "請從 /inbox 中選擇申請",
        "/inbox から申請を選択してください",
        "/inbox 에서 요청을 선택하세요",
        "selecciona una solicitud en /inbox"
    ],
    "Only approve code you trust. Decline with /decline ID." => [
        "仅批准可信代码。拒绝请用 /decline ID。",
        "僅批准可信程式碼。拒絕請用 /decline ID。",
        "信頼するコードだけを承認してください。拒否するには /decline ID を使います。",
        "신뢰하는 코드만 승인하세요. /decline ID 명령으로 거부하세요.",
        "Aprueba solo código de confianza. Usa /decline ID para rechazar."
    ],
    "No requests are waiting." => [
        "暂无待审申请。",
        "暫無待審申請。",
        "保留中の申請はありません。",
        "대기 중인 요청이 없습니다.",
        "No hay solicitudes pendientes."
    ],
    "Script requests" => [
        "脚本申请",
        "指令碼申請",
        "スクリプト申請",
        "스크립트 요청",
        "Solicitudes de scripts"
    ],
    "unclosed quote in /review" => [
        "/review 中的引号未闭合",
        "/review 中的引號未閉合",
        "/review の引用符が閉じていません",
        "/review 따옴표가 닫히지 않았습니다",
        "falta cerrar las comillas en /review"
    ],
    "Approve only after reading all the source. No model or job will start now." => [
        "请阅读全部源码后再批准。此操作不会调用模型或启动作业。",
        "請閱讀全部原始碼後再批准。此操作不會調用模型或啟動作業。",
        "ソースを最後まで読んでから承認してください。今はモデルもジョブも開始しません。",
        "소스 전체를 확인한 후 승인하세요. 지금은 모델이나 작업이 시작되지 않습니다.",
        "Aprueba solo tras leer todo el código. Ahora no se inicia ningún modelo ni trabajo."
    ],
    "Review incoming script" => [
        "审阅收到的脚本",
        "審閱收到的指令碼",
        "受信したスクリプトを確認",
        "받은 스크립트 검토",
        "Revisar script recibido"
    ],
    "Decline script request?" => [
        "拒绝脚本申请吗？",
        "拒絕指令碼申請嗎？",
        "スクリプト申請を拒否しますか？",
        "스크립트 요청을 거부할까요?",
        "¿Rechazar la solicitud de script?"
    ],
    "Resume a delivery with /launch ID. Each request has one run ID." => [
        "用 /launch ID 继续处理申请。每个申请对应一个运行 ID。",
        "用 /launch ID 繼續處理申請。每個申請對應一個執行 ID。",
        "/launch ID で送信手続きを再開できます。申請ごとに実行 ID は 1 つです。",
        "/launch ID 로 전달을 재개하세요. 요청마다 실행 ID가 하나씩 있습니다.",
        "Reanuda una entrega con /launch ID. Cada solicitud tiene un ID de ejecución."
    ],
    "No recent deliveries." => [
        "暂无发送记录。",
        "暫無傳送紀錄。",
        "最近の送信はありません。",
        "최근 전송이 없습니다.",
        "No hay entregas recientes."
    ],
    "Sent for review" => [
        "已发送待审",
        "已傳送待審",
        "確認を依頼済み",
        "검토 요청 보냄",
        "Enviado a revisión"
    ],
    "choose a request from /sent" => [
        "请从 /sent 中选择申请",
        "請從 /sent 中選擇申請",
        "/sent から申請を選択してください",
        "/sent 에서 요청을 선택하세요",
        "elige una solicitud en /sent"
    ],
    "unknown review action" => [
        "未知的审批操作",
        "未知的審批操作",
        "不明な確認操作",
        "알 수 없는 검토 작업",
        "acción de revisión desconocida"
    ],

    // stream
    "Preparing request" => [
        "正在准备请求",
        "正在準備請求",
        "依頼を準備中",
        "요청 준비 중",
        "Preparando solicitud"
    ],
    "Draft reply" => [
        "回答草稿",
        "回答草稿",
        "回答の下書き",
        "답변 초안",
        "Borrador de respuesta"
    ],
    "Receiving response" => [
        "正在接收回答",
        "正在接收回答",
        "回答を受信中",
        "응답 수신 중",
        "Recibiendo respuesta"
    ],
    "Waiting for agent" => [
        "正在等待 Agent",
        "正在等待 Agent",
        "エージェントを待機中",
        "에이전트 대기 중",
        "Esperando al agente"
    ],

    // presets
    "Charcoal and sky blue" => [
        "炭灰与天蓝",
        "炭灰與天藍",
        "チャコールと空色",
        "차콜과 하늘색",
        "Carbón y azul cielo"
    ],
    "Porcelain and navy" => [
        "瓷白与海军蓝",
        "瓷白與海軍藍",
        "陶器の白と紺色",
        "도자기색과 남색",
        "Porcelana y azul marino"
    ],
    "Terminal defaults and reverse video" => [
        "终端默认配色，反色高亮",
        "終端機預設配色，反色醒目提示",
        "端末の標準色と反転表示",
        "터미널 기본색과 반전 표시",
        "Colores de la terminal y vídeo inverso"
    ],
    "High contrast on pure black" => [
        "纯黑底色，高对比度",
        "純黑底色，高對比度",
        "純黒の高コントラスト",
        "순수 검정 바탕의 고대비",
        "Alto contraste sobre negro puro"
    ],
    "Frost blue on polar slate" => [
        "灰蓝与冰蓝",
        "灰藍與冰藍",
        "石板色に氷の青",
        "짙은 청회색 바탕의 얼음색",
        "Azul hielo sobre pizarra polar"
    ],
    "Electric blue on indigo" => [
        "靛青与亮蓝",
        "靛青與亮藍",
        "藍色に鮮やかな青",
        "남색 바탕의 일렉트릭 블루",
        "Azul eléctrico sobre índigo"
    ],
    "Mauve and peach on graphite" => [
        "石墨灰、淡紫与蜜桃色",
        "石墨灰、淡紫與蜜桃色",
        "黒鉛色に薄紫と桃色",
        "흑연색 바탕의 연보라와 복숭아색",
        "Malva y melocotón sobre grafito"
    ],
    "Bubblegum pink on violet" => [
        "紫罗兰与亮粉",
        "紫羅蘭與亮粉",
        "紫に鮮やかなピンク",
        "자주색 바탕의 분홍색",
        "Rosa chicle sobre violeta"
    ],
    "Amber and lime on warm stone" => [
        "暖灰、琥珀与青柠色",
        "暖灰、琥珀與青檸色",
        "暖かな石色に琥珀とライム",
        "따뜻한 돌빛 위의 호박색과 라임색",
        "Ámbar y lima sobre piedra cálida"
    ],
    "Sea glass and moss on pine" => [
        "松绿、海玻璃绿与苔绿",
        "松綠、海玻璃綠與苔綠",
        "松葉色に海のガラス色と苔色",
        "솔잎색 바탕의 바다 유리색과 이끼색",
        "Vidrio marino y musgo sobre pino"
    ],
    "Iris and raspberry on milk" => [
        "乳白、鸢尾紫与覆盆子色",
        "乳白、鳶尾紫與覆盆子色",
        "乳白色にアヤメと木苺色",
        "우윳빛 바탕의 붓꽃색과 산딸기색",
        "Iris y frambuesa sobre blanco leche"
    ],
    "Deep teal on warm parchment" => [
        "暖米色与深青色",
        "暖米色與深青色",
        "羊皮紙色に深い青緑",
        "따뜻한 양피지 바탕의 짙은 청록",
        "Verde azulado oscuro sobre pergamino"
    ],
    "Berry and cedar on rosewater" => [
        "浅玫瑰、浆果与雪松色",
        "淺玫瑰、漿果與雪松色",
        "淡いバラ色にベリーと杉色",
        "연분홍 바탕의 베리색과 삼나무색",
        "Frutos rojos y cedro sobre rosa pálido"
    ],

    // preview
    "No color" => [
        "无颜色",
        "無顏色",
        "色なし",
        "색상 없음",
        "Sin color"
    ],
    "256 colors" => [
        "256 色",
        "256 色",
        "256 色",
        "256색",
        "256 colores"
    ],
    "Truecolor" => [
        "真彩色",
        "真彩色",
        "フルカラー",
        "트루컬러",
        "Color verdadero"
    ],
    "Appearance   /   Preview" => [
        "外观   /   预览",
        "外觀   /   預覽",
        "外観   /   プレビュー",
        "모양   /   미리 보기",
        "Apariencia   /   Vista previa"
    ],
    "active · saved " => [
        "当前 · 已保存 ",
        "目前 · 已儲存 ",
        "使用中 · 保存済み ",
        "사용 중 · 저장됨 ",
        "activo · guardado "
    ],
    "active " => [
        "当前 ",
        "目前 ",
        "使用中 ",
        "사용 중 ",
        "activo "
    ],
    "saved " => [
        "已保存 ",
        "已儲存 ",
        "保存済み ",
        "저장됨 ",
        "guardado "
    ],
    "  Compare both devices." => [
        "  比较两台设备。",
        "  比較兩台裝置。",
        "  両方のデバイスを比較。",
        "  두 기기를 비교하세요.",
        "  Compara ambos dispositivos."
    ],
    "  ● Online" => [
        "  ● 在线",
        "  ● 上線",
        "  ● オンライン",
        "  ● 온라인",
        "  ● En línea"
    ],
    "Ask a follow-up…" => [
        "继续追问…",
        "繼續追問…",
        "続けて質問…",
        "추가 질문하기…",
        "Haz otra pregunta…"
    ],
    "  › You    " => [
        "  › 你    ",
        "  › 你    ",
        "  › あなた    ",
        "  › 나    ",
        "  › Tú    "
    ],
    "Compare both devices." => [
        "比较两台设备。",
        "比較兩台裝置。",
        "両方のデバイスを比較。",
        "두 기기를 비교하세요.",
        "Compara ambos dispositivos."
    ],
    "↑↓ Preview   Enter Use this session   S Save default   Esc Cancel" => [
        "↑↓ 预览   Enter 本次使用   S 保存默认   Esc 取消",
        "↑↓ 預覽   Enter 本次使用   S 儲存預設   Esc 取消",
        "↑↓ プレビュー   Enter このセッションで使用   S 既定として保存   Esc キャンセル",
        "↑↓ 미리 보기   Enter 이 세션에 사용   S 기본값 저장   Esc 취소",
        "↑↓ Vista previa   Enter Usar esta sesión   S Guardar por defecto   Esc Cancelar"
    ],
    "↑↓ Try  Enter Use  S Save  Esc Back" => [
        "↑↓ 预览  Enter 使用  S 保存  Esc 返回",
        "↑↓ 預覽  Enter 使用  S 儲存  Esc 返回",
        "↑↓ 試す  Enter 使用  S 保存  Esc 戻る",
        "↑↓ 체험  Enter 사용  S 저장  Esc 뒤로",
        "↑↓ Probar  Enter Usar  S Guardar  Esc Volver"
    ],
    "  › You" => [
        "  › 你",
        "  › 你",
        "  › あなた",
        "  › 나",
        "  › Tú"
    ],
    "  Master   " => [
        "  主 Agent   ",
        "  主 Agent   ",
        "  マスター   ",
        "  마스터   ",
        "  Principal   "
    ],
    "2 results verified" => [
        "已校验 2 个结果",
        "已驗證 2 個結果",
        "結果 2 件を検証済み",
        "결과 2개 검증됨",
        "2 resultados verificados"
    ],
    "  ! Review grant" => [
        "  ! 审阅授权",
        "  ! 審閱授權",
        "  ! 許可を確認",
        "  ! 권한 검토",
        "  ! Revisar permiso"
    ],
    "   3 attempts left" => [
        "   还可尝试 3 次",
        "   還可嘗試 3 次",
        "   残り 3 回",
        "   시도 3회 남음",
        "   quedan 3 intentos"
    ],

    // theme
    "Unknown theme. Use /theme to preview choices." => [
        "未知主题。请用 /theme 预览可选项。",
        "未知主題。請用 /theme 預覽可選項。",
        "不明なテーマです。/theme で選択肢をプレビューしてください。",
        "알 수 없는 테마입니다. /theme 에서 미리 보세요.",
        "Tema desconocido. Usa /theme para ver las opciones."
    ],
    " The environment overrides it at startup." => [
        " 启动时会优先使用环境变量。",
        " 啟動時會優先使用環境變量。",
        " 起動時は環境変数の設定が優先されます。",
        " 시작 시 환경 변수가 우선합니다.",
        " Al iniciar prevalece la variable de entorno."
    ],

    // workspace
    "Restricted" => [
        "受限",
        "受限",
        "制限中",
        "제한됨",
        "Restringido"
    ],
    "Read only · session" => [
        "只读 · 本次",
        "只讀 · 本次",
        "読み取り専用 · このセッション",
        "읽기 전용 · 세션",
        "Solo lectura · sesión"
    ],
    "Read only · saved" => [
        "只读 · 已记住",
        "只讀 · 已記住",
        "読み取り専用 · 保存済み",
        "읽기 전용 · 저장됨",
        "Solo lectura · guardado"
    ],
    "Working directory   /   Read access" => [
        "工作目录   /   只读访问",
        "工作目錄   /   只讀訪問",
        "作業ディレクトリ   /   読み取り権限",
        "작업 디렉터리   /   읽기 권한",
        "Directorio de trabajo   /   Acceso de lectura"
    ],
    "Open another directory with /open PATH" => [
        "用 /open 路径 切换目录",
        "用 /open 路徑 切換目錄",
        "/open PATH で別のディレクトリを開く",
        "/open PATH 로 다른 디렉터리 열기",
        "Abre otro directorio con /open PATH"
    ],
    "Revoke access. Send no workspace files." => [
        "撤销信任。不发送工作目录中的文件。",
        "撤銷信任。不傳送工作目錄中的檔案。",
        "許可を取り消す。ワークスペースのファイルは送信しません。",
        "권한을 철회합니다. 작업 공간 파일을 보내지 않습니다.",
        "Revocar acceso. No se enviarán archivos del espacio de trabajo."
    ],
    "Trust for this session" => [
        "仅本次信任",
        "僅本次信任",
        "このセッションのみ信頼",
        "이 세션에서만 신뢰",
        "Confiar durante esta sesión"
    ],
    "The master may read and send text to its provider. No writes." => [
        "允许主 Agent 读取文本并发送给模型服务商，不能写入。",
        "允許主 Agent 讀取文字併傳送給模型服務商，不能寫入。",
        "マスターはテキストを読み、プロバイダーへ送信できます。書き込みはできません。",
        "마스터는 텍스트를 읽고 제공업체에 보낼 수 있습니다. 쓰기는 불가합니다.",
        "El agente principal puede leer texto y enviarlo a su proveedor. No puede escribir."
    ],
    "Remember this directory" => [
        "记住此目录",
        "記住此目錄",
        "このディレクトリを記憶する",
        "이 디렉터리 기억",
        "Recordar este directorio"
    ],
    "Allow read-only sharing with the selected master on future visits." => [
        "下次打开时也允许所选主 Agent 只读查看和发送文件。",
        "下次開啟時也允許所選主 Agent 只讀查看和傳送檔案。",
        "次回以降も選択したマスターに読み取り専用の共有を許可します。",
        "다음 방문에도 선택한 마스터에게 읽기 전용 공유를 허용합니다.",
        "Permitir compartir en modo de solo lectura con el agente principal elegido en futuras visitas."
    ],

    // models
    "invalid model setting" => [
        "模型设置无效",
        "模型設定無效",
        "無効なモデル設定",
        "잘못된 모델 설정",
        "configuración de modelo no válida"
    ],
    "Current model" => [
        "当前模型",
        "目前模型",
        "現在のモデル",
        "현재 모델",
        "Modelo actual"
    ],
    "Recent model" => [
        "最近使用",
        "最近使用",
        "最近のモデル",
        "최근 모델",
        "Modelo reciente"
    ],
    "Codex cache" => [
        "Codex 缓存",
        "Codex 快取",
        "Codex キャッシュ",
        "Codex 캐시",
        "Caché de Codex"
    ],
    "Claude alias" => [
        "Claude 别名",
        "Claude 別名",
        "Claude の別名",
        "Claude 별칭",
        "Alias de Claude"
    ],
    "Example ID" => [
        "示例模型名",
        "示例模型名",
        "ID の例",
        "ID 예시",
        "ID de ejemplo"
    ],

    // node
    "worker not responding. Check sundancer node status and job logs. No process was stopped" => [
        "工作节点没有响应。请查看 sundancer node status 和作业日志。未停止任何进程",
        "工作節點沒有回應。請查看 sundancer node status 和作業日誌。未停止任何程式",
        "ワーカーから応答がありません。sundancer node status とジョブのログを確認してください。プロセスは停止していません",
        "워커가 응답하지 않습니다. sundancer node status 및 작업 로그를 확인하세요. 프로세스를 중지하지 않았습니다",
        "el nodo no responde. Consulta sundancer node status y los registros del trabajo. No se detuvo ningún proceso"
    ],
    "worker is in the foreground or managed elsewhere. Stop it in its own terminal after work finishes. No process was stopped" => [
        "工作节点正在前台或由其他程序管理。请等待任务完成，在原终端停止它。未停止任何进程",
        "工作節點正在前台或由其他程式管理。請等待任務完成，在原終端機停止它。未停止任何程式",
        "ワーカーはフォアグラウンドか外部の管理下で実行中です。作業完了後に元の端末で停止してください。プロセスは停止していません",
        "워커가 전경에서 실행 중이거나 외부에서 관리됩니다. 작업이 끝나면 원래 터미널에서 중지하세요. 프로세스를 중지하지 않았습니다",
        "el nodo está en primer plano o lo gestiona otro proceso. Detenlo en su terminal cuando termine el trabajo. No se detuvo ningún proceso"
    ],
    "more than one worker matched. Check job list" => [
        "匹配到多个工作节点。请查看 job list",
        "匹配到多個工作節點。請查看 job list",
        "複数のワーカーが一致しました。job list を確認してください",
        "워커가 둘 이상 일치합니다. job list 를 확인하세요",
        "coincide más de un nodo. Consulta job list"
    ],
    "the worker already exited" => [
        "工作节点已退出",
        "工作節點已離開",
        "ワーカーは終了済みです",
        "워커가 이미 종료됐습니다",
        "el nodo ya terminó"
    ],
    "shutdown is still pending. Check sundancer node status" => [
        "正在关闭。请查看 sundancer node status",
        "正在關閉。請查看 sundancer node status",
        "終了を待機中です。sundancer node status を確認してください",
        "종료 대기 중입니다. sundancer node status 를 확인하세요",
        "el apagado sigue pendiente. Consulta sundancer node status"
    ],
    "This device is already serving." => [
        "本机工作节点已启动。",
        "本機工作節點已啟動。",
        "このデバイスはすでに稼働中です。",
        "이 기기는 이미 서비스 중입니다.",
        "Este dispositivo ya está en servicio."
    ],
    "This device is already serving. Use /restart to upgrade its worker for nearby pairing." => [
        "本机工作节点已运行。可用 /restart 升级工作节点以支持附近配对。",
        "本機工作節點已執行。可用 /restart 升級工作節點以支援附近配對。",
        "このデバイスは稼働中です。近くのデバイスとペアリングするには /restart でワーカーを更新してください。",
        "이 기기는 이미 서비스 중입니다. 근거리 페어링을 사용하려면 /restart 로 워커를 업데이트하세요.",
        "Este dispositivo ya está en servicio. Usa /restart para actualizar el nodo y detectar equipos cercanos."
    ],
    "a worker holds this workspace. Check sundancer node status" => [
        "工作区已被一个工作节点占用。请查看 sundancer node status",
        "工作區已被一個工作節點佔用。請查看 sundancer node status",
        "このワークスペースはワーカーが使用中です。sundancer node status を確認してください",
        "워커가 이 작업 공간을 사용 중입니다. sundancer node status 를 확인하세요",
        "un nodo usa este espacio. Consulta sundancer node status"
    ],
    "worker changed. Review /restart again" => [
        "工作节点已变化，请重新审阅 /restart",
        "工作節點已變化，請重新審閱 /restart",
        "ワーカーが変わりました。/restart をもう一度確認してください",
        "워커가 바뀌었습니다. /restart 를 다시 검토하세요",
        "el nodo cambió. Revisa /restart de nuevo"
    ],
    "could not confirm the new worker. Check sundancer node status" => [
        "无法确认新工作节点。请查看 sundancer node status",
        "無法確認新工作節點。請查看 sundancer node status",
        "新しいワーカーを確認できません。sundancer node status を確認してください",
        "새 워커를 확인할 수 없습니다. sundancer node status 를 확인하세요",
        "no se pudo confirmar el nodo nuevo. Consulta sundancer node status"
    ],

    // language
    "1 handoff" => [
        "切换 1 次",
        "切換 1 次",
        "引き継ぎ 1 回",
        "인계 1회",
        "1 traspaso"
    ],

    // recovery
    "Insufficient grant budget" => [
        "授权次数不足",
        "授權次數不足",
        "許可の残り回数が不足しています",
        "남은 권한 횟수 부족",
        "Permisos insuficientes"
    ],
    "Some targets are unconfirmed. Check their status below." => [
        "部分目标暂时无法确认，详见下方状态。",
        "部分目標暫時無法確認，詳見下方狀態。",
        "未確認の対象があります。下の状態を確認してください。",
        "확인되지 않은 대상이 있습니다. 아래 상태를 확인하세요.",
        "Hay destinos sin confirmar. Consulta su estado a continuación."
    ],
    "budget reserved for another stage" => [
        "授权次数已留给其他阶段",
        "授權次數已留給其他階段",
        "別のステージに残す許可枠です",
        "다른 단계를 위해 남긴 권한입니다",
        "uso reservado para otra etapa"
    ],
    "Remaining stages need more grant uses. Check /grants before planning only unfinished work." => [
        "剩余阶段的授权次数不足。请先检查 /grants，仅重新安排未完成的工作。",
        "剩餘階段的授權次數不足。請先檢查 /grants，僅重新安排未完成的工作。",
        "残りのステージに許可が足りません。/grants を確認し、未完了の作業のみ計画してください。",
        "남은 단계에 더 많은 권한이 필요합니다. /grants 를 확인한 뒤 미완료 작업만 다시 계획하세요.",
        "Las etapas pendientes requieren más usos. Revisa /grants y planifica solo el trabajo pendiente."
    ],
    "pipeline ID already belongs to a different plan" => [
        "此流水线 ID 已用于其他计划",
        "此流水線 ID 已用於其他計劃",
        "このパイプライン ID は別のプランで使用されています",
        "다른 계획이 이미 사용하는 파이프라인 ID입니다",
        "el ID del flujo ya pertenece a otro plan"
    ],
    "Automatic refresh stopped. Check /fleet and /grants." => [
        "自动刷新已停止。请检查 /fleet 和 /grants。",
        "自動重新整理已停止。請檢查 /fleet 和 /grants。",
        "自動更新を停止しました。/fleet と /grants を確認してください。",
        "자동 새로고침이 멈췄습니다. /fleet 과 /grants 를 확인하세요.",
        "La actualización automática se detuvo. Revisa /fleet y /grants."
    ],
    "Tracking is only available in this session." => [
        "仅本次会话可跟踪进度。",
        "僅本次工作階段可跟蹤進度。",
        "追跡はこのセッションのみ有効です。",
        "이 세션에서만 추적할 수 있습니다.",
        "El seguimiento solo está disponible en esta sesión."
    ],
    "Tracking stopped. Running work continues." => [
        "已停止跟踪，正在执行的任务将继续运行。",
        "已停止跟蹤，正在執行的任務將繼續執行。",
        "追跡を停止しました。実行中の作業は継続します。",
        "추적이 중지됐습니다. 실행 중인 작업은 계속됩니다.",
        "Seguimiento detenido. El trabajo en curso continúa."
    ],
    "Status checks only. /tracking off stops following without cancelling work." => [
        "仅查询状态。输入 /tracking off 可停止跟踪，任务继续运行。",
        "僅查詢狀態。輸入 /tracking off 可停止跟蹤，任務繼續執行。",
        "状態確認のみ。/tracking off で作業を取り消さず追跡を終了。",
        "상태만 확인합니다. /tracking off 로 작업을 취소하지 않고 추적을 멈춥니다.",
        "Solo se consulta el estado. /tracking off detiene el seguimiento sin cancelar el trabajo."
    ],
    "Awaiting approval" => [
        "等待审批",
        "等待審批",
        "承認待ち",
        "승인 대기 중",
        "Pendiente de aprobación"
    ],
    "No active checks." => [
        "当前没有跟踪项目。",
        "目前沒有跟蹤專案。",
        "追跡中の項目はありません。",
        "추적 중인 항목이 없습니다.",
        "No hay seguimientos activos."
    ],
    "Tracking" => [
        "进度跟踪",
        "進度跟蹤",
        "追跡",
        "추적",
        "Seguimiento"
    ],
    "Follow active tasks and approvals" => [
        "跟踪任务与审批进度",
        "跟蹤任務與審批進度",
        "進行中のタスクと承認を追跡",
        "작업 및 승인 진행 상황 추적",
        "Seguir tareas y aprobaciones activas"
    ],
    "Local diagnostics" => [
        "本机诊断",
        "本機診斷",
        "ローカル診断",
        "로컬 진단",
        "Diagnóstico local"
    ],
    "Checking local storage and job records…" => [
        "正在检查本机存储和作业记录…",
        "正在檢查本機儲存和作業紀錄…",
        "ローカルの容量とジョブの記録を確認中…",
        "로컬 저장소와 작업 기록 확인 중…",
        "Comprobando el almacenamiento y los registros locales…"
    ],
    "Check the original job before submitting again." => [
        "再次提交前请先核对原作业。",
        "再次提交前請先核對原作業。",
        "再送信前に元のジョブを確認してください。",
        "다시 제출하기 전에 원래 작업을 확인하세요.",
        "Revisa el trabajo original antes de volver a enviarlo."
    ],
    "Inspect /history, fix the destination, then use /resume RUN." => [
        "查看 /history，修复目标目录后使用 /resume RUN。",
        "查看 /history，修復目標目錄後使用 /resume RUN。",
        "/history で確認し、保存先を修正して /resume RUN で再開します。",
        "/history 확인 후 대상 경로를 수정하고 /resume RUN 으로 재개하세요.",
        "Revisa /history, corrige el destino y usa /resume RUN."
    ],
    "Export counts, version and platform locally. No upload." => [
        "导出统计、版本和平台信息，仅保存在本机。",
        "導出統計、版本和平台資訊，僅儲存在本機。",
        "集計、バージョンと環境をローカルに保存します。アップロードしません。",
        "통계, 버전과 플랫폼을 로컬에만 저장합니다.",
        "Exporta recuentos, versión y plataforma en local. Sin subir datos."
    ],
    "Snapshot mismatch. Verify the input ID on each worker." => [
        "快照不匹配。请在各执行端核对输入快照 ID。",
        "快照不匹配。請在各執行端核對輸入快照 ID。",
        "スナップショットが一致しません。各ワーカーの入力 ID を確認してください。",
        "스냅샷이 일치하지 않습니다. 각 워커에서 입력 ID를 확인하세요.",
        "La instantánea no coincide. Comprueba el ID de entrada en cada equipo."
    ],
    "No compatible grant for pinned inputs" => [
        "没有与指定输入匹配的授权",
        "沒有與指定輸入匹配的授權",
        "指定した入力に対応する許可がありません",
        "지정한 입력과 일치하는 권한이 없습니다",
        "No hay autorización compatible con las entradas fijadas"
    ],
}
