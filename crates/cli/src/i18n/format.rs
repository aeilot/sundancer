// English => Simplified Chinese, Traditional Chinese, Japanese, Korean, Spanish.
format_catalog! {
    "Coding workspace {id}   ·   Shift+Tab Code" => ["编程工作区 {id}   ·   Shift+Tab 切换到编程", "編程工作區 {id}   ·   Shift+Tab 切換到編程", "ワークスペース {id}   ·   Shift+Tab コード", "작업 공간 {id}   ·   Shift+Tab 코드", "Espacio {id}   ·   Shift+Tab Código"],
    "{} coding workspaces are open   ·   /cow list, then /cow use ID" => ["有 {} 个未完成的编程工作区   ·   先 /cow list，再 /cow use ID", "有 {} 個未完成的編程工作區   ·   先 /cow list，再 /cow use ID", "未完了のワークスペース {} 件   ·   /cow list の後 /cow use ID", "미완료 작업 공간 {}개   ·   /cow list 후 /cow use ID", "{} espacios de código abiertos   ·   /cow list y luego /cow use ID"],
    "{}d" => ["{}天", "{}天", "{}日", "{}일", "{}d"],
    "{} ago" => ["{}前", "{}前", "{}前", "{} 전", "hace {}"],
    "{} / {} approved" => [
        "已批准 {} / {}",
        "已核准 {} / {}",
        "承認済み {} / {}",
        "승인 {} / {}",
        "{} / {} aprobados"
    ],
    "{} paired   ·   {} waiting" => [
        "{} 台已配对   ·   {} 项待审批",
        "已配對 {} 部   ·   待審核 {} 項",
        "{} 台ペア済み   ·   {} 件待機",
        "페어링 {}대   ·   대기 {}개",
        "{} vinculados   ·   {} en espera"
    ],
    "{} runs   ·   timeout {}s   ·   grant {}s" => [
        "{} 次运行   ·   超时 {} 秒   ·   授权 {} 秒",
        "執行 {} 次   ·   逾時 {} 秒   ·   授權 {} 秒",
        "{} 回   ·   制限 {} 秒   ·   許可 {} 秒",
        "실행 {}회   ·   제한 {}초   ·   권한 {}초",
        "{} ejecuciones   ·   límite {} s   ·   permiso {} s"
    ],
    "{} B new   ·   {} B reused" => [
        "新增 {} B   ·   复用 {} B",
        "新增 {} B   ·   重用 {} B",
        "新規 {} B   ·   再利用 {} B",
        "신규 {} B   ·   재사용 {} B",
        "{} B nuevos   ·   {} B reutilizados"
    ],
    "{} tests passed" => [
        "{} 项测试通过",
        "{} 項測試通過",
        "{} 件のテスト成功",
        "테스트 {}개 통과",
        "{} pruebas superadas"
    ],
    "Restored {} controllers   ·   /recovery" => [
        "已恢复 {} 个控制器   ·   /recovery",
        "已復原 {} 個控制器   ·   /recovery",
        "コントローラーを {} 件復旧   ·   /recovery",
        "컨트롤러 {}개 복구   ·   /recovery",
        "{} controladores recuperados   ·   /recovery"
    ],
    "Workspace   {} allocated   ·   {} files" => [
        "工作区   占用 {}   ·   {} 个文件",
        "工作區   使用 {}   ·   {} 個檔案",
        "作業領域   使用量 {}   ·   {} ファイル",
        "작업 공간   {} 사용   ·   파일 {}개",
        "Espacio de trabajo   {} en disco   ·   {} archivos"
    ],
    "Snapshots {}   ·   Attempts {}   ·   Results {}" => [
        "快照 {}   ·   任务 {}   ·   结果 {}",
        "快照 {}   ·   任務 {}   ·   結果 {}",
        "スナップショット {}   ·   試行 {}   ·   結果 {}",
        "스냅샷 {}   ·   시도 {}   ·   결과 {}",
        "Instantáneas {}   ·   Intentos {}   ·   Resultados {}"
    ],
    "Eligible after {}d   {}   ·   {} files" => [
        "满 {} 天可清理   {}   ·   {} 个文件",
        "滿 {} 天可清理   {}   ·   {} 個檔案",
        "{} 日経過、削除可   {}   ·   {} ファイル",
        "{}일 이후 삭제 가능   {}   ·   파일 {}개",
        "Tras {} días se pueden borrar   {}   ·   {} archivos"
    ],
    "Automatic retention   {}d" => [
        "自动保留   {} 天",
        "自動保留   {} 天",
        "自動保持   {} 日",
        "자동 보존   {}일",
        "Retención automática   {} días"
    ],
    "Removed {} from {} files" => [
        "已清理 {}，共 {} 个文件",
        "已清理 {}，共 {} 個檔案",
        "{} を削除、{} ファイル",
        "{} 삭제, 파일 {}개",
        "Se borraron {} en {} archivos"
    ],
    "Export   {}  →  {}" => [
        "允许导出   {}  →  {}",
        "允許匯出   {}  →  {}",
        "出力を許可   {}  →  {}",
        "내보내기 허용   {}  →  {}",
        "Exportar   {}  →  {}"
    ],
    "Input   {} / {} / {}  →  {}  ·  ≤ {} bytes" => [
        "允许输入   {} / {} / {}  →  {}  ·  ≤ {} 字节",
        "允許輸入   {} / {} / {}  →  {}  ·  ≤ {} 位元組",
        "入力   {} / {} / {}  →  {}  ·  ≤ {} バイト",
        "입력   {} / {} / {}  →  {}  ·  ≤ {}바이트",
        "Entrada   {} / {} / {}  →  {}  ·  ≤ {} bytes"
    ],
    // containers
    "Execution   {backend}   ·   offline microVM" => [
        "执行   {backend}   ·   离线微虚拟机",
        "執行   {backend}   ·   離線微虛擬機",
        "実行環境   {backend}   ·   オフライン microVM",
        "실행 환경   {backend}   ·   오프라인 microVM",
        "Ejecución   {backend}   ·   microVM sin red"
    ],
    "Execution   {backend}   ·   fresh offline container" => [
        "执行   {backend}   ·   新建离线容器",
        "執行   {backend}   ·   新建離線容器",
        "実行環境   {backend}   ·   新規オフラインコンテナ",
        "실행 환경   {backend}   ·   새 오프라인 컨테이너",
        "Ejecución   {backend}   ·   contenedor nuevo sin red"
    ],
    "Execution   {backend}   ·   shared files and network" => [
        "执行   {backend}   ·   共享文件与网络",
        "執行   {backend}   ·   共享檔案與網路",
        "実行環境   {backend}   ·   ファイルとネットワークを共有",
        "실행 환경   {backend}   ·   파일 및 네트워크 공유",
        "Ejecución   {backend}   ·   archivos y red compartidos"
    ],
    "Execution   {backend}   ·   no sandbox" => [
        "执行   {backend}   ·   无沙箱",
        "執行   {backend}   ·   無沙箱",
        "実行環境   {backend}   ·   サンドボックスなし",
        "실행 환경   {backend}   ·   샌드박스 없음",
        "Ejecución   {backend}   ·   sin aislamiento"
    ],

    // fleet
    "unknown or ambiguous device @{name}, see /fleet" => [
        "设备 @{name} 不存在或名称有歧义，请查看 /fleet",
        "裝置 @{name} 不存在或名稱有歧義，請查看 /fleet",
        "@{name} は不明か候補が複数あります。/fleet を確認してください",
        "@{name} 기기가 없거나 여러 개입니다. /fleet을 확인하세요",
        "Dispositivo @{name} desconocido o ambiguo. Consulta /fleet"
    ],

    // managed
    "Managed Skill   {}" => [
        "托管的 Skill   {}",
        "托管的 Skill   {}",
        "管理対象の Skill   {}",
        "관리 중인 Skill   {}",
        "Skill gestionada   {}"
    ],
    "Workspace   {}" => [
        "工作区   {}",
        "工作區   {}",
        "ワークスペース   {}",
        "작업 공간   {}",
        "Espacio de trabajo   {}"
    ],
    "Server   {} {}" => [
        "服务   {} {}",
        "服務   {} {}",
        "サーバー   {} {}",
        "서버   {} {}",
        "Servidor   {} {}"
    ],
    "Disconnect {}" => [
        "断开 {}",
        "斷開 {}",
        "{} の接続を解除",
        "{} 연결 해제",
        "Desconectar {}"
    ],

    // integration
    "Connect {}" => [
        "连接 {}",
        "連線 {}",
        "{} を接続",
        "{} 연결",
        "Conectar {}"
    ],
    "User Skill   {}" => [
        "用户 Skill   {}",
        "使用者 Skill   {}",
        "ユーザーの Skill   {}",
        "사용자 Skill   {}",
        "Skill del usuario   {}"
    ],
    "User MCP   sundancer ({mode})" => [
        "用户 MCP   sundancer（{mode}）",
        "使用者 MCP   sundancer（{mode}）",
        "ユーザーの MCP   sundancer ({mode})",
        "사용자 MCP   sundancer ({mode})",
        "MCP del usuario   sundancer ({mode})"
    ],

    // actions
    "@{alias} · no matching grant. Try /request @{alias}" => [
        "@{alias} · 无匹配授权。可用 /request @{alias} 申请",
        "@{alias} · 無匹配授權。可用 /request @{alias} 申請",
        "@{alias} · 該当する許可がありません。/request @{alias} を試してください",
        "@{alias} · 일치하는 권한이 없습니다. /request @{alias} 명령을 사용하세요",
        "@{alias} · Sin permiso compatible. Prueba /request @{alias}"
    ],
    "No active grant for {name}. Check /grants, use /request or approve a script with /grant on the worker." => [
        "{name} 暂无有效授权。用 /grants 查看、/request 申请，或在工作节点上用 /grant 批准脚本。",
        "{name} 暫無有效授權。用 /grants 查看、/request 申請，或在工作節點上用 /grant 批准指令碼。",
        "{name} の有効な許可がありません。/grants を確認し、/request で依頼するか、ワーカーで /grant を使ってスクリプトを許可してください。",
        "{name}에 활성 권한이 없습니다. /grants로 확인하고 /request로 요청하거나 워커에서 /grant로 스크립트를 승인하세요.",
        "No hay permisos activos para {name}. Consulta /grants, usa /request o autoriza un script con /grant en el nodo."
    ],
    "Multiple grants on @{}. Choose --grant ID." => [
        "@{} 有多项授权。请用 --grant ID 指定。",
        "@{} 有多項授權。請用 --grant ID 指定。",
        "@{} に複数の許可があります。--grant ID で選んでください。",
        "@{}에 권한이 여러 개 있습니다. --grant ID로 선택하세요.",
        "Hay varios permisos en @{}. Elige uno con --grant ID."
    ],
    "Agent   {}   ·   {} handoffs" => [
        "Agent   {}   ·   切换 {} 次",
        "Agent   {}   ·   切換 {} 次",
        "エージェント   {}   ·   引き継ぎ {} 回",
        "에이전트   {}   ·   인계 {}회",
        "Agente   {}   ·   {} relevos"
    ],
    "Arguments   {}" => [
        "参数   {}",
        "參數   {}",
        "引数   {}",
        "인수   {}",
        "Argumentos   {}"
    ],
    "Outputs   {}" => [
        "输出   {}",
        "輸出   {}",
        "出力   {}",
        "출력   {}",
        "Salidas   {}"
    ],
    "For /grant   --draft {} --interpreter {interpreter}" => [
        "用于 /grant   --draft {} --interpreter {interpreter}",
        "用於 /grant   --draft {} --interpreter {interpreter}",
        "/grant 用   --draft {} --interpreter {interpreter}",
        "/grant 옵션   --draft {} --interpreter {interpreter}",
        "Para /grant   --draft {} --interpreter {interpreter}"
    ],
    "Script draft   /   {}" => [
        "脚本草稿   /   {}",
        "指令碼草稿   /   {}",
        "スクリプトの下書き   /   {}",
        "스크립트 초안   /   {}",
        "Borrador de script   /   {}"
    ],
    "This device   {}" => [
        "本机   {}",
        "本機   {}",
        "このデバイス   {}",
        "이 기기   {}",
        "Este dispositivo   {}"
    ],
    "Worker   {}   ·   {} → {}" => [
        "工作节点   {}   ·   {} → {}",
        "工作節點   {}   ·   {} → {}",
        "ワーカー   {}   ·   {} → {}",
        "워커   {}   ·   {} → {}",
        "Nodo   {}   ·   {} → {}"
    ],
    "Worker ready   ·   Sundancer {}   ·   {}" => [
        "工作节点已就绪   ·   Sundancer {}   ·   {}",
        "工作節點已就緒   ·   Sundancer {}   ·   {}",
        "ワーカー準備完了   ·   Sundancer {}   ·   {}",
        "워커 준비 완료   ·   Sundancer {}   ·   {}",
        "Nodo listo   ·   Sundancer {}   ·   {}"
    ],
    "Paired with {}. No work authorized." => [
        "已与 {} 配对。未授予工作权限。",
        "已與 {} 配對。未授予工作權限。",
        "{} とペアリングしました。タスクの実行は許可されていません。",
        "{} 기기와 페어링했습니다. 실행을 허가한 작업은 없습니다.",
        "Vinculación con {} completada. No se autorizó ninguna tarea."
    ],
    "Address verified for @{}. Reconnects will use the saved route." => [
        "已为 @{} 验证地址。重新连接将使用保存的地址。",
        "已為 @{} 驗證位址。重新連線將使用儲存的位址。",
        "@{} のアドレスを確認しました。再接続には保存した経路を使います。",
        "@{} 주소를 확인했습니다. 다시 연결할 때 저장된 경로를 사용합니다.",
        "Dirección de @{} verificada. Se usará la ruta guardada al reconectar."
    ],
    "Use /node to start the worker. {e}" => [
        "请用 /node 启动工作节点。{e}",
        "請用 /node 啟動工作節點。{e}",
        "/node でワーカーを起動してください。{e}",
        "/node로 워커를 시작하세요. {e}",
        "Inicia el nodo con /node. {e}"
    ],
    "Paired with {}. {message}" => [
        "已与 {} 配对。{message}",
        "已與 {} 配對。{message}",
        "{} とペアリングしました。{message}",
        "{} 기기와 페어링했습니다. {message}",
        "Vinculación con {} completada. {message}"
    ],
    "Granted {} to @{}. Use /grants here to review." => [
        "已将 {} 授予 @{}。用 /grants here 查看。",
        "已將 {} 授予 @{}。用 /grants here 查看。",
        "@{1} に {0} を許可しました。/grants here で確認できます。",
        "@{1}에 {0} 권한을 부여했습니다. /grants here로 확인하세요.",
        "Permiso {} concedido a @{}. Consulta /grants here."
    ],
    "Revoked {id}. Running processes continue." => [
        "已撤销 {id}。已启动的进程会继续执行。",
        "已撤銷 {id}。已啟動的程式會繼續執行。",
        "{id} を取り消しました。実行中のプロセスは続行します。",
        "{id} 권한을 철회했습니다. 실행 중인 프로세스는 계속됩니다.",
        "Permiso {id} revocado. Los procesos activos continúan."
    ],
    "Source   {}   ·   no model call" => [
        "来源   {}   ·   不调用模型",
        "來源   {}   ·   不調用模型",
        "ソース   {}   ·   モデル呼び出しなし",
        "소스   {}   ·   모델 호출 없음",
        "Código   {}   ·   sin llamadas al modelo"
    ],
    "{} / {} verified    {} missing or invalid    {} attempts" => [
        "已校验 {} / {}    {} 个缺失或无效    尝试 {} 次",
        "已驗證 {} / {}    {} 個缺失或無效    嘗試 {} 次",
        "{} / {} 検証済み    {} 件が欠落または無効    試行 {} 回",
        "{} / {} 검증됨    {}개 누락 또는 무효    시도 {}회",
        "{} / {} verificados    {} ausentes o no válidos    {} intentos"
    ],
    "Results   {}" => [
        "结果   {}",
        "結果   {}",
        "結果   {}",
        "결과   {}",
        "Resultados   {}"
    ],
    "Top {} on @{}   ·   {} repeats per winner" => [
        "前 {} 项，基准 @{}   ·   每项复测 {} 次",
        "前 {} 項，基準 @{}   ·   每項復測 {} 次",
        "@{1} の上位 {0} 件   ·   各 {2} 回再実行",
        "@{1}의 상위 {0}개   ·   각각 {2}회 반복",
        "Mejores {} en @{}   ·   {} repeticiones por ganador"
    ],
    "{}{}   @{} / @{}   {:.3}×   n={} each" => [
        "{}{}   @{} / @{}   {:.3}×   各 {} 个样本",
        "{}{}   @{} / @{}   {:.3}×   各 {} 個樣本",
        "{}{}   @{} / @{}   {:.3}×   各 n={}",
        "{}{}   @{} / @{}   {:.3}×   각각 n={}",
        "{}{}   @{} / @{}   {:.3}×   n={} por grupo"
    ],
    "Report   /   {run}" => [
        "报告   /   {run}",
        "報告   /   {run}",
        "レポート   /   {run}",
        "보고서   /   {run}",
        "Informe   /   {run}"
    ],
    "{}. Use /design for a new script." => [
        "{}。用 /design 设计新脚本。",
        "{}。用 /design 設計新指令碼。",
        "{}。新しいスクリプトには /design を使ってください。",
        "{}. 새 스크립트는 /design으로 만드세요.",
        "{}. Usa /design para un script nuevo."
    ],
    "Planner   {agent}   ·   {handoffs}   ·   /usage for recorded tokens" => [
        "规划器   {agent}   ·   {handoffs}   ·   用 /usage 查看 Token 记录",
        "規劃器   {agent}   ·   {handoffs}   ·   用 /usage 查看 Token 紀錄",
        "プランナー   {agent}   ·   {handoffs}   ·   記録済みトークンは /usage",
        "계획 에이전트   {agent}   ·   {handoffs}   ·   토큰 기록은 /usage",
        "Planificador   {agent}   ·   {handoffs}   ·   tokens registrados en /usage"
    ],
    "Skipped   {s}" => [
        "已跳过   {s}",
        "已跳過   {s}",
        "スキップ   {s}",
        "건너뜀   {s}",
        "Omitido   {s}"
    ],

    // alerts
    "Run {id}" => [
        "实验 {id}",
        "實驗 {id}",
        "実行 {id}",
        "실행 {id}",
        "Ejecución {id}"
    ],
    "Pipeline {id}" => [
        "流水线 {id}",
        "流水線 {id}",
        "パイプライン {id}",
        "파이프라인 {id}",
        "Flujo {id}"
    ],
    "Plan {id}" => [
        "计划 {id}",
        "計劃 {id}",
        "計画 {id}",
        "계획 {id}",
        "Plan {id}"
    ],
    "Script {id}" => [
        "脚本 {id}",
        "指令碼 {id}",
        "スクリプト {id}",
        "스크립트 {id}",
        "Script {id}"
    ],

    // availability
    "{n} attempts left" => [
        "剩余 {n} 次",
        "剩餘 {n} 次",
        "残り {n} 回",
        "{n}회 남음",
        "Quedan {n} intentos"
    ],
    "   +{others} more" => [
        "   另有 {others} 项",
        "   另有 {others} 項",
        "   他 {others} 件",
        "   외 {others}개",
        "   +{others} más"
    ],
    "New grant   @{}   {mission} / {name}   ·   {count}{extra}" => [
        "新授权   @{}   {mission} / {name}   ·   {count}{extra}",
        "新授權   @{}   {mission} / {name}   ·   {count}{extra}",
        "新しい許可   @{}   {mission} / {name}   ·   {count}{extra}",
        "새 권한   @{}   {mission} / {name}   ·   {count}{extra}",
        "Nuevo permiso   @{}   {mission} / {name}   ·   {count}{extra}"
    ],

    // conversation
    "Master answered   ·   {agent}   ·   no work started" => [
        "主 Agent 已回答   ·   {agent}   ·   未启动任务",
        "主 Agent 已回答   ·   {agent}   ·   未啟動任務",
        "メインエージェントが回答   ·   {agent}   ·   タスクは未開始",
        "주 에이전트 응답   ·   {agent}   ·   시작한 작업 없음",
        "Respuesta del agente principal   ·   {agent}   ·   sin tareas iniciadas"
    ],
    "Plan accepted   ·   /pipeline {id}" => [
        "已接受计划   ·   /pipeline {id}",
        "已接受計劃   ·   /pipeline {id}",
        "計画を承認しました   ·   /pipeline {id}",
        "계획 승인됨   ·   /pipeline {id}",
        "Plan aceptado   ·   /pipeline {id}"
    ],
    "Drafted by {}   ·   {}" => [
        "由 {} 起草   ·   {}",
        "由 {} 起草   ·   {}",
        "作成   {}   ·   {}",
        "초안 작성   {}   ·   {}",
        "Borrador de {}   ·   {}"
    ],
    "Review master plan   /   {}" => [
        "审阅主 Agent 计划   /   {}",
        "審閱主 Agent 計劃   /   {}",
        "メインエージェントの計画を確認   /   {}",
        "주 에이전트 계획 검토   /   {}",
        "Revisar plan principal   /   {}"
    ],
    "{} to review" => [
        "{} 项待审批",
        "{} 項待審批",
        "要確認 {} 件",
        "검토 대기 {}건",
        "{} por revisar"
    ],
    "{} turns" => [
        "{} 轮对话",
        "{} 輪對話",
        "{} ターン",
        "대화 {}회",
        "{} turnos"
    ],
    "Selected   {list}" => [
        "所选设备   {list}",
        "所選裝置   {list}",
        "選択済み   {list}",
        "선택됨   {list}",
        "Selección   {list}"
    ],
    "Read only   ·   {}" => [
        "只读访问   ·   {}",
        "只讀訪問   ·   {}",
        "読み取り専用   ·   {}",
        "읽기 전용   ·   {}",
        "Solo lectura   ·   {}"
    ],

    // device
    "Device   /   @{name}" => [
        "设备   /   @{name}",
        "裝置   /   @{name}",
        "デバイス   /   @{name}",
        "기기   /   @{name}",
        "Dispositivo   /   @{name}"
    ],
    "@{name}   ·   unavailable" => [
        "@{name}   ·   不可用",
        "@{name}   ·   不可用",
        "@{name}   ·   利用不可",
        "@{name}   ·   사용 불가",
        "@{name}   ·   no disponible"
    ],
    "Online   ·   {} {}   ·   Sundancer {}" => [
        "在线   ·   {} {}   ·   Sundancer {}",
        "上線   ·   {} {}   ·   Sundancer {}",
        "オンライン   ·   {} {}   ·   Sundancer {}",
        "온라인   ·   {} {}   ·   Sundancer {}",
        "En línea   ·   {} {}   ·   Sundancer {}"
    ],
    "Version mismatch   ·   UI {}. Finish active work, update and restart the worker." => [
        "版本不匹配   ·   界面版本 {}。请等待当前任务完成，再更新并重启工作节点。",
        "版本不匹配   ·   介面版本 {}。請等待目前任務完成，再更新並重新啟動工作節點。",
        "バージョン不一致   ·   UI {}。作業完了後にワーカーを更新し、再起動してください。",
        "버전 불일치   ·   UI {}. 실행 중인 작업이 끝나면 워커를 업데이트하고 다시 시작하세요.",
        "Versiones distintas   ·   Interfaz {}. Termina las tareas, actualiza y reinicia el nodo."
    ],
    "System   {}" => [
        "系统   {}",
        "系統   {}",
        "システム   {}",
        "시스템   {}",
        "Sistema   {}"
    ],
    "CPU   {}   ·   {} logical" => [
        "CPU   {}   ·   {} 个逻辑核心",
        "CPU   {}   ·   {} 個邏輯核心",
        "CPU   {}   ·   論理 {}",
        "CPU   {}   ·   논리 {}개",
        "CPU   {}   ·   {} lógicas"
    ],
    "RAM   {ram}   ·   GPU   {}" => [
        "内存   {ram}   ·   GPU   {}",
        "記憶體   {ram}   ·   GPU   {}",
        "RAM   {ram}   ·   GPU   {}",
        "RAM   {ram}   ·   GPU   {}",
        "RAM   {ram}   ·   GPU   {}"
    ],
    "Load 1m   {load}   ·   {} running   ·   {} queued" => [
        "1 分钟负载   {load}   ·   {} 个运行中   ·   {} 个排队中",
        "1 分鐘負載   {load}   ·   {} 個執行中   ·   {} 個排隊中",
        "負荷 1 分   {load}   ·   実行中 {}   ·   待機中 {}",
        "1분 부하   {load}   ·   실행 중 {}   ·   대기 {}",
        "Carga 1 min   {load}   ·   {} en curso   ·   {} en cola"
    ],
    "Runtimes   {}" => [
        "运行环境   {}",
        "執行環境   {}",
        "実行環境   {}",
        "런타임   {}",
        "Entornos   {}"
    ],
    "Analysts   {}   ·   {analysts}" => [
        "分析 Agent   {}   ·   {analysts}",
        "分析 Agent   {}   ·   {analysts}",
        "分析担当   {}   ·   {analysts}",
        "분석 에이전트   {}   ·   {analysts}",
        "Analistas   {}   ·   {analysts}"
    ],
    "Grants   {active} usable for {}   ·   {} listed" => [
        "授权   {active} 个可用于 {}   ·   共列出 {} 个",
        "授權   {active} 個可用於 {}   ·   共列出 {} 個",
        "許可   {} で利用可能 {active} 件   ·   一覧 {} 件",
        "권한   {}에 사용 가능 {active}개   ·   목록 {}개",
        "Permisos   {active} disponibles para {}   ·   {} en la lista"
    ],

    // direct
    "Check /device @{label} and /node on the worker." => [
        "请用 /device @{label} 检查设备，确认对方已启动 /node。",
        "請用 /device @{label} 檢查裝置，確認對方已啟動 /node。",
        "/device @{label} とワーカー側の /node を確認してください。",
        "/device @{label} 및 워커의 /node를 확인하세요.",
        "Consulta /device @{label} y /node en el nodo."
    ],
    "Mission {mission}   ·   grant {grant}   ·   task {task}" => [
        "项目 {mission}   ·   授权 {grant}   ·   任务 {task}",
        "專案 {mission}   ·   授權 {grant}   ·   任務 {task}",
        "ミッション {mission}   ·   許可 {grant}   ·   タスク {task}",
        "미션 {mission}   ·   권한 {grant}   ·   작업 {task}",
        "Misión {mission}   ·   permiso {grant}   ·   tarea {task}"
    ],
    "Arguments  {}" => [
        "参数  {}",
        "參數  {}",
        "引数  {}",
        "인수  {}",
        "Argumentos  {}"
    ],
    "Pool {}   ·   timeout {}" => [
        "资源池 {}   ·   超时 {}",
        "資源池 {}   ·   逾時 {}",
        "プール {}   ·   タイムアウト {}",
        "풀 {}   ·   제한 시간 {}",
        "Grupo {}   ·   límite de tiempo {}"
    ],
    "{n}s" => [
        "{n} 秒",
        "{n} 秒",
        "{n} 秒",
        "{n}초",
        "{n} s"
    ],
    "Outputs  {}" => [
        "输出  {}",
        "輸出  {}",
        "出力  {}",
        "출력  {}",
        "Salidas  {}"
    ],
    "{left} new attempts left. An identical replay is free." => [
        "剩余 {left} 次尝试。重放完全相同的请求不额外计次。",
        "剩餘 {left} 次嘗試。重放完全相同的請求不額外計次。",
        "新規試行は残り {left} 回。同一の再送は消費しません。",
        "새 시도 {left}회 남음. 동일 요청을 다시 보내도 차감되지 않습니다.",
        "Quedan {left} intentos nuevos. Repetir la misma solicitud no consume intentos."
    ],
    "Mission {mission}   ·   task {task}" => [
        "项目 {mission}   ·   任务 {task}",
        "專案 {mission}   ·   任務 {task}",
        "ミッション {mission}   ·   タスク {task}",
        "미션 {mission}   ·   작업 {task}",
        "Misión {mission}   ·   tarea {task}"
    ],
    "Direct tasks   /   @{label}" => [
        "单个任务   /   @{label}",
        "單個任務   /   @{label}",
        "直接タスク   /   @{label}",
        "직접 작업   /   @{label}",
        "Tareas directas   /   @{label}"
    ],
    "grant {}" => [
        "授权 {}",
        "授權 {}",
        "許可 {}",
        "권한 {}",
        "permiso {}"
    ],
    "{state}   ·   last known" => [
        "{state}   ·   上次记录",
        "{state}   ·   上次紀錄",
        "{state}   ·   最終確認時",
        "{state}   ·   마지막 확인 상태",
        "{state}   ·   último estado conocido"
    ],
    "{state}   ·   exit {code}" => [
        "{state}   ·   退出码 {code}",
        "{state}   ·   離開碼 {code}",
        "{state}   ·   終了 {code}",
        "{state}   ·   종료 {code}",
        "{state}   ·   salida {code}"
    ],
    "{}   ·   {mission} / {task}   ·   grant {}" => [
        "{}   ·   {mission} / {task}   ·   授权 {}",
        "{}   ·   {mission} / {task}   ·   授權 {}",
        "{}   ·   {mission} / {task}   ·   許可 {}",
        "{}   ·   {mission} / {task}   ·   권한 {}",
        "{}   ·   {mission} / {task}   ·   permiso {}"
    ],
    "Exit code  {code}" => [
        "退出码  {code}",
        "離開碼  {code}",
        "終了コード  {code}",
        "종료 코드  {code}",
        "Código de salida  {code}"
    ],
    "Progress  {progress}" => [
        "进度  {progress}",
        "進度  {progress}",
        "進捗  {progress}",
        "진행률  {progress}",
        "Progreso  {progress}"
    ],
    "{}   ·   {} bytes" => [
        "{}   ·   {} 字节",
        "{}   ·   {} 位元組",
        "{}   ·   {} バイト",
        "{}   ·   {}바이트",
        "{}   ·   {} bytes"
    ],
    "Refresh with /tasks @{label} {mission} {task}" => [
        "刷新 /tasks @{label} {mission} {task}",
        "重新整理 /tasks @{label} {mission} {task}",
        "/tasks @{label} {mission} {task} で更新",
        "/tasks @{label} {mission} {task} 명령으로 새로고침",
        "Actualiza con /tasks @{label} {mission} {task}"
    ],
    "Stop with /cancel @{label} {mission} {task}" => [
        "停止 /cancel @{label} {mission} {task}",
        "停止 /cancel @{label} {mission} {task}",
        "/cancel @{label} {mission} {task} で停止",
        "/cancel @{label} {mission} {task} 명령으로 중지",
        "Detén con /cancel @{label} {mission} {task}"
    ],

    // editor
    "{} · ← Back" => [
        "{} · ← 返回",
        "{} · ← 返回",
        "{} · ← 戻る",
        "{} · ← 뒤로",
        "{} · ← Volver"
    ],

    // files
    "File   {}   ·   {} bytes" => [
        "文件   {}   ·   {} 字节",
        "檔案   {}   ·   {} 位元組",
        "ファイル   {}   ·   {} バイト",
        "파일   {}   ·   {}바이트",
        "Archivo   {}   ·   {} bytes"
    ],
    "Save to   {}" => [
        "保存到   {}",
        "儲存到   {}",
        "保存先   {}",
        "저장 위치   {}",
        "Guardar en   {}"
    ],
    "{} records   ·   columns {}–{} / {}" => [
        "{} 条记录   ·   第 {}–{} 列，共 {} 列",
        "{} 條紀錄   ·   第 {}–{} 列，共 {} 列",
        "{} 件   ·   列 {}～{} / {}",
        "레코드 {}개   ·   열 {}–{} / {}",
        "{} registros   ·   columnas {}–{} / {}"
    ],
    "{} bytes   ·   over 128 KiB. Verification runs on download." => [
        "{} 字节   ·   超过 128 KiB。下载时校验。",
        "{} 位元組   ·   超過 128 KiB。下載時驗證。",
        "{} バイト   ·   128 KiB を超えています。ダウンロード時に検証します。",
        "{}바이트   ·   128 KiB를 초과합니다. 다운로드 시 검증합니다.",
        "{} bytes   ·   supera los 128 KiB. Se verifica al descargar."
    ],
    "Verified   {} bytes   ·   binary file" => [
        "已校验   {} 字节   ·   二进制文件",
        "已驗證   {} 位元組   ·   二進制檔案",
        "検証済み   {} バイト   ·   バイナリファイル",
        "검증됨   {}바이트   ·   바이너리 파일",
        "Verificado   {} bytes   ·   archivo binario"
    ],
    "Verified   {} bytes   ·   {mode}" => [
        "已校验   {} 字节   ·   {mode}",
        "已驗證   {} 位元組   ·   {mode}",
        "検証済み   {} バイト   ·   {mode}",
        "검증됨   {}바이트   ·   {mode}",
        "Verificado   {} bytes   ·   {mode}"
    ],
    "{} bytes" => [
        "{} 字节",
        "{} 位元組",
        "{} バイト",
        "{}바이트",
        "{} bytes"
    ],
    "{}   ·   {skipped} earlier bytes omitted" => [
        "{}   ·   已省略前 {skipped} 字节",
        "{}   ·   已省略前 {skipped} 位元組",
        "{}   ·   先頭 {skipped} バイトを省略",
        "{}   ·   앞 {skipped}바이트 생략",
        "{}   ·   se omitieron {skipped} bytes anteriores"
    ],
    "Local log   /   {id}" => [
        "本机日志   /   {id}",
        "本機日誌   /   {id}",
        "ローカルログ   /   {id}",
        "로컬 로그   /   {id}",
        "Registro local   /   {id}"
    ],

    // grants
    "{seconds}s" => [
        "{seconds} 秒",
        "{seconds} 秒",
        "{seconds} 秒",
        "{seconds}초",
        "{seconds} s"
    ],
    "{}m" => [
        "{} 分钟",
        "{} 分鐘",
        "{} 分",
        "{}분",
        "{} min"
    ],
    "{}h {}m" => [
        "{} 小时 {} 分钟",
        "{} 小時 {} 分鐘",
        "{} 時間 {} 分",
        "{}시간 {}분",
        "{} h {} min"
    ],
    "{left}/{total} attempts" => [
        "剩余 {left}/{total} 次",
        "剩餘 {left}/{total} 次",
        "試行 {left}/{total} 回",
        "시도 {left}/{total}회",
        "{left}/{total} intentos"
    ],
    "{total} max" => [
        "最多 {total} 次",
        "最多 {total} 次",
        "最大 {total}",
        "최대 {total}",
        "máx. {total}"
    ],
    "{left} of {total} attempts left" => [
        "还可尝试 {left} 次，共 {total} 次",
        "還可嘗試 {left} 次，共 {total} 次",
        "残り {left} / {total} 回",
        "시도 {left}/{total}회 남음",
        "Quedan {left} de {total} intentos"
    ],
    "{total} attempts total" => [
        "共可尝试 {total} 次",
        "共可嘗試 {total} 次",
        "合計 {total} 回",
        "총 {total}회",
        "{total} intentos en total"
    ],
    "expires in {}" => [
        "{} 后过期",
        "{} 後過期",
        "あと {} で期限切れ",
        "{} 후 만료",
        "caduca en {}"
    ],
    "Timeout   {}" => [
        "超时   {}",
        "逾時   {}",
        "タイムアウト   {}",
        "제한 시간   {}",
        "Tiempo límite   {}"
    ],
    "Worker   {} {}   ·   {}" => [
        "工作节点   {} {}   ·   {}",
        "工作節點   {} {}   ·   {}",
        "ワーカー   {} {}   ·   {}",
        "워커   {} {}   ·   {}",
        "Nodo   {} {}   ·   {}"
    ],
    "Execution   {}   ·   sandbox enabled" => [
        "执行   {}   ·   已启用沙箱",
        "執行   {}   ·   已啟用沙箱",
        "実行環境   {}   ·   サンドボックス有効",
        "실행 환경   {}   ·   샌드박스 사용",
        "Ejecución   {}   ·   aislamiento activo"
    ],
    "Execution   {}   ·   no sandbox" => [
        "执行   {}   ·   无沙箱",
        "執行   {}   ·   無沙箱",
        "実行環境   {}   ·   サンドボックスなし",
        "실행 환경   {}   ·   샌드박스 없음",
        "Ejecución   {}   ·   sin aislamiento"
    ],
    "Device   {}" => [
        "设备   {}",
        "裝置   {}",
        "デバイス   {}",
        "기기   {}",
        "Dispositivo   {}"
    ],
    "Append arguments in order   ·   {}" => [
        "按顺序补充参数   ·   {}",
        "按順序補充參數   ·   {}",
        "引数を順番に追加   ·   {}",
        "인수를 순서대로 추가   ·   {}",
        "Añade los argumentos en orden   ·   {}"
    ],
    "Mission {}   ·   grant {}   ·   pool {}" => [
        "项目 {}   ·   授权 {}   ·   资源池 {}",
        "專案 {}   ·   授權 {}   ·   資源池 {}",
        "ミッション {}   ·   許可 {}   ·   プール {}",
        "미션 {}   ·   권한 {}   ·   풀 {}",
        "Misión {}   ·   permiso {}   ·   grupo {}"
    ],
    "Caller @{}   {}" => [
        "调用方 @{}   {}",
        "調用方 @{}   {}",
        "呼び出し元 @{}   {}",
        "호출자 @{}   {}",
        "Solicitante @{}   {}"
    ],
    "Script   {}" => [
        "脚本   {}",
        "指令碼   {}",
        "スクリプト   {}",
        "스크립트   {}",
        "Script   {}"
    ],
    "Interpreter   {}" => [
        "解释器   {}",
        "解釋器   {}",
        "インタープリター   {}",
        "인터프리터   {}",
        "Intérprete   {}"
    ],
    "Attempts   {}   ·   timeout   {}   ·   {}s remaining" => [
        "尝试次数   {}   ·   超时   {}   ·   剩余 {} 秒",
        "嘗試次數   {}   ·   逾時   {}   ·   剩餘 {} 秒",
        "試行   {}   ·   タイムアウト   {}   ·   残り {} 秒",
        "시도   {}   ·   제한 시간   {}   ·   {}초 남음",
        "Intentos   {}   ·   tiempo límite   {}   ·   quedan {} s"
    ],
    "Share   {}" => [
        "共享   {}",
        "共享   {}",
        "共有   {}",
        "공유   {}",
        "Compartir   {}"
    ],
    "Argument {}   {range}" => [
        "参数 {}   {range}",
        "參數 {}   {range}",
        "引数 {}   {range}",
        "인수 {}   {range}",
        "Argumento {}   {range}"
    ],
    "{n} left" => [
        "剩余 {n} 次",
        "剩餘 {n} 次",
        "残り {n}",
        "{n} 남음",
        "quedan {n}"
    ],
    "issued · {count}" => [
        "已授权 · {count}",
        "已授權 · {count}",
        "発行済み · {count}",
        "발급됨 · {count}",
        "concedido · {count}"
    ],
    "Use /revoke {} to review revocation." => [
        "用 /revoke {} 审阅撤销请求。",
        "用 /revoke {} 審閱撤銷請求。",
        "/revoke {} で取り消し内容を確認します。",
        "/revoke {} 명령으로 철회를 검토하세요.",
        "Revisa la revocación con /revoke {}."
    ],

    // language
    "Language saved   ·   {}" => [
        "已保存界面语言   ·   {}",
        "已儲存介面語言   ·   {}",
        "言語を保存しました   ·   {}",
        "언어 저장됨   ·   {}",
        "Idioma guardado   ·   {}"
    ],

    // mod
    "{:.1}% left" => [
        "剩余 {:.1}%",
        "剩餘 {:.1}%",
        "残り {:.1}%",
        "{:.1}% 남음",
        "queda {:.1}%"
    ],
    "reset in {}m" => [
        "{} 分钟后重置",
        "{} 分鐘後重設",
        "{} 分後にリセット",
        "{}분 후 초기화",
        "reinicio en {} min"
    ],
    "{} agent requests   ·   {} with usage   ·   {} without usage   ·   {} unresolved" => [
        "共 {} 次 Agent 请求   ·   {} 次有用量   ·   {} 次无用量   ·   {} 次状态未明",
        "共 {} 次 Agent 請求   ·   {} 次有用量   ·   {} 次無用量   ·   {} 次狀態未明",
        "エージェントへの依頼 {} 件   ·   使用量あり {} 件   ·   なし {} 件   ·   未確認 {} 件",
        "에이전트 요청 {}건   ·   사용량 있음 {}건   ·   미보고 {}건   ·   미확인 {}건",
        "{} solicitudes   ·   {} con uso   ·   {} sin datos   ·   {} sin resolver"
    ],
    "Check   sundancer agent result --from {peer} --id {}" => [
        "检查   sundancer agent result --from {peer} --id {}",
        "檢查   sundancer agent result --from {peer} --id {}",
        "確認   sundancer agent result --from {peer} --id {}",
        "확인   sundancer agent result --from {peer} --id {}",
        "Comprobar   sundancer agent result --from {peer} --id {}"
    ],
    "Unresolved   {}   {}" => [
        "状态未明   {}   {}",
        "狀態未明   {}   {}",
        "未確認   {}   {}",
        "미확인   {}   {}",
        "Sin resolver   {}   {}"
    ],
    "{}   ·   {} tokens" => [
        "{}   ·   {} 个 Token",
        "{}   ·   {} 個 Token",
        "{}   ·   {} トークン",
        "{}   ·   토큰 {}개",
        "{}   ·   {} tokens"
    ],
    "  {} in   {} out   {} cached   {} cache writes" => [
        "  输入 {}   输出 {}   已缓存 {}   写入缓存 {}",
        "  輸入 {}   輸出 {}   已快取 {}   寫入快取 {}",
        "  入力 {}   出力 {}   キャッシュ {}   キャッシュ書き込み {}",
        "  입력 {}   출력 {}   캐시 {}   캐시 쓰기 {}",
        "  {} entrada   {} salida   {} en caché   {} escritos en caché"
    ],
    "Agent · → Models · {current}" => [
        "Agent · → 模型 · {current}",
        "Agent · → 模型 · {current}",
        "エージェント · → モデル · {current}",
        "에이전트 · → 모델 · {current}",
        "Agente · → Modelos · {current}"
    ],
    "Mission · {id}" => [
        "项目 · {id}",
        "專案 · {id}",
        "ミッション · {id}",
        "미션 · {id}",
        "Misión · {id}"
    ],
    "no run for mission {mission}" => [
        "项目 {mission} 暂无实验",
        "專案 {mission} 暫無實驗",
        "ミッション {mission} の実行はありません",
        "미션 {mission}의 실행 기록이 없습니다",
        "No hay ejecuciones de la misión {mission}"
    ],
    "{}   ·   {} / {} valid   ·   {} pending" => [
        "{}   ·   {} / {} 有效   ·   {} 项待处理",
        "{}   ·   {} / {} 有效   ·   {} 項待處理",
        "{}   ·   有効 {} / {}   ·   保留中 {}",
        "{}   ·   유효 {} / {}   ·   대기 {}",
        "{}   ·   {} / {} válidos   ·   {} pendientes"
    ],
    "{} attempts   ·   {} retried   ·   {} failed   ·   {} blocked" => [
        "尝试 {} 次   ·   {} 项已重试   ·   {} 项失败   ·   {} 项受阻",
        "嘗試 {} 次   ·   {} 項已重試   ·   {} 項失敗   ·   {} 項受阻",
        "試行 {}   ·   再試行 {}   ·   失敗 {}   ·   ブロック {}",
        "시도 {}   ·   재시도 {}   ·   실패 {}   ·   차단 {}",
        "{} intentos   ·   {} reintentos   ·   {} fallidos   ·   {} bloqueados"
    ],
    "{} / {} received by workers" => [
        "工作节点已接收 {} / {}",
        "工作節點已接收 {} / {}",
        "ワーカー受領済み {} / {}",
        "워커 수신 {} / {}",
        "{} / {} recibidos por los nodos"
    ],
    "@{}   {} valid   ·   {} active" => [
        "@{}   {} 有效   ·   {} 活跃",
        "@{}   {} 有效   ·   {} 活躍",
        "@{}   有効 {}   ·   実行中 {}",
        "@{}   유효 {}   ·   활성 {}",
        "@{}   {} válidos   ·   {} activos"
    ],
    "Controller stopped. Use /resume {run} to reconnect." => [
        "控制端已停止。用 /resume {run} 重新连接。",
        "控制端已停止。用 /resume {run} 重新連線。",
        "コントローラーが停止しました。/resume {run} で再接続できます。",
        "컨트롤러가 중지되었습니다. /resume {run} 명령으로 다시 연결하세요.",
        "Controlador detenido. Vuelve a conectar con /resume {run}."
    ],
    "Progress   /   {run}" => [
        "进度   /   {run}",
        "進度   /   {run}",
        "進捗   /   {run}",
        "진행 상황   /   {run}",
        "Progreso   /   {run}"
    ],
    "Waiting for {names}   ·   use /review there. Esc to stop checking. Resume with /launch {id}" => [
        "正在等待 {names}   ·   请在对方设备上用 /review 审阅。按 Esc 停止检查，用 /launch {id} 继续。",
        "正在等待 {names}   ·   請在對方裝置上用 /review 審閱。按 Esc 停止檢查，用 /launch {id} 繼續。",
        "{names} を待機中   ·   相手側で /review。Esc で確認を停止、/launch {id} で再開",
        "{names} 대기 중   ·   상대 기기에서 /review. Esc로 확인 중지, /launch {id} 명령으로 재개",
        "Esperando a {names}   ·   usa /review allí. Esc para dejar de comprobar. Reanuda con /launch {id}"
    ],
    "Controller   {job}   ·   /jobs" => [
        "控制端   {job}   ·   /jobs",
        "控制端   {job}   ·   /jobs",
        "コントローラー   {job}   ·   /jobs",
        "컨트롤러   {job}   ·   /jobs",
        "Controlador   {job}   ·   /jobs"
    ],
    "New local grants   ·   {name}   ·   {warning}" => [
        "新本机授权   ·   {name}   ·   {warning}",
        "新本機授權   ·   {name}   ·   {warning}",
        "新規ローカル許可   ·   {name}   ·   {warning}",
        "새 로컬 권한   ·   {name}   ·   {warning}",
        "Nuevos permisos locales   ·   {name}   ·   {warning}"
    ],
    "Task {}   ·   Tab for status" => [
        "任务 {}   ·   按 Tab 查看状态",
        "任務 {}   ·   按 Tab 查看狀態",
        "タスク {}   ·   Tab で状態を表示",
        "작업 {}   ·   Tab으로 상태 보기",
        "Tarea {}   ·   Tab para ver el estado"
    ],
    "Analysis ready   ·   /history {id}" => [
        "分析完成   ·   /history {id}",
        "分析完成   ·   /history {id}",
        "分析完了   ·   /history {id}",
        "분석 완료   ·   /history {id}",
        "Análisis listo   ·   /history {id}"
    ],
    "Command  {}" => [
        "命令  {}",
        "命令  {}",
        "コマンド  {}",
        "명령  {}",
        "Orden  {}"
    ],
    "Your ID   {}" => [
        "你的 ID   {}",
        "你的 ID   {}",
        "自分の ID   {}",
        "내 ID   {}",
        "Tu ID   {}"
    ],
    "Private address   {v}   ·   no multicast lookup" => [
        "私有地址   {v}   ·   不使用组播查找",
        "私有位址   {v}   ·   不使用組播查找",
        "プライベートアドレス   {v}   ·   マルチキャスト検索なし",
        "사설 주소   {v}   ·   멀티캐스트 검색 안 함",
        "Dirección privada   {v}   ·   sin búsqueda multidifusión"
    ],
    "/run {}   v{}   ·   {}   ·   {} devices" => [
        "/run {}   v{}   ·   {}   ·   {} 台设备",
        "/run {}   v{}   ·   {}   ·   {} 台裝置",
        "/run {}   v{}   ·   {}   ·   デバイス {} 台",
        "/run {}   v{}   ·   {}   ·   기기 {}대",
        "/run {}   v{}   ·   {}   ·   {} dispositivos"
    ],
    "Saved {} v{}   ·   /run {} to reuse" => [
        "已保存 {} v{}   ·   用 /run {} 复用",
        "已儲存 {} v{}   ·   用 /run {} 復用",
        "{} v{} を保存しました   ·   /run {} で再利用",
        "{} v{} 저장됨   ·   /run {} 명령으로 재사용",
        "Guardado {} v{}   ·   reutiliza con /run {}"
    ],
    "{run} paused. Active work continues." => [
        "{run} 已暂停。当前任务将继续运行。",
        "{run} 已暫停。目前任務將繼續執行。",
        "{run} を一時停止しました。実行中の作業は続行します。",
        "{run} 일시 중지됨. 실행 중인 작업은 계속됩니다.",
        "{run} en pausa. Las tareas activas continúan."
    ],
    "{tokens} recorded tokens   ·   {turns} usage records" => [
        "已记录 {tokens} 个 Token   ·   {turns} 条用量记录",
        "已紀錄 {tokens} 個 Token   ·   {turns} 條用量紀錄",
        "記録済みトークン {tokens}   ·   使用記録 {turns} 件",
        "기록된 토큰 {tokens}개   ·   사용 기록 {turns}건",
        "{tokens} tokens registrados   ·   {turns} registros de uso"
    ],
    "Language   {language}   ·   {}   ·   at most one launch each" => [
        "脚本语言   {language}   ·   {}   ·   每个最多启动一次",
        "指令碼語言   {language}   ·   {}   ·   每個最多啟動一次",
        "言語   {language}   ·   {}   ·   各 1 回まで起動",
        "언어   {language}   ·   {}   ·   각각 최대 1회 실행",
        "Lenguaje   {language}   ·   {}   ·   un inicio por agente como máximo"
    ],
    "Run {id}   ·   {}   ·   at most one launch each" => [
        "实验 {id}   ·   {}   ·   每个最多启动一次",
        "實驗 {id}   ·   {}   ·   每個最多啟動一次",
        "実行 {id}   ·   {}   ·   各 1 回まで起動",
        "실행 {id}   ·   {}   ·   각각 최대 1회 실행",
        "Ejecución {id}   ·   {}   ·   un inicio por agente como máximo"
    ],
    "Previous question   {}" => [
        "上次问题   {}",
        "上次問題   {}",
        "前の質問   {}",
        "이전 질문   {}",
        "Pregunta anterior   {}"
    ],
    "Previous summary   {}" => [
        "上次摘要   {}",
        "上次摘要   {}",
        "前の要約   {}",
        "이전 요약   {}",
        "Resumen anterior   {}"
    ],
    "Eligible CLIs   {}   ·   at most one attempt each" => [
        "可用 CLI   {}   ·   每个最多尝试一次",
        "可用 CLI   {}   ·   每個最多嘗試一次",
        "利用可能な CLI   {}   ·   各 1 回まで試行",
        "사용 가능한 CLI   {}   ·   각각 최대 1회 시도",
        "CLI aptas   {}   ·   un intento por CLI como máximo"
    ],

    // models
    "Default model   ·   {name}" => [
        "默认模型   ·   {name}",
        "預設模型   ·   {name}",
        "既定のモデル   ·   {name}",
        "기본 모델   ·   {name}",
        "Modelo predeterminado   ·   {name}"
    ],
    "Model saved   ·   {agent}   ·   {choice}" => [
        "已保存模型   ·   {agent}   ·   {choice}",
        "已儲存模型   ·   {agent}   ·   {choice}",
        "モデルを保存しました   ·   {agent}   ·   {choice}",
        "모델 저장됨   ·   {agent}   ·   {choice}",
        "Modelo guardado   ·   {agent}   ·   {choice}"
    ],
    "Local analyst enabled   ·   {mission}   ·   {agent}   ·   /agents list" => [
        "已授权本机分析 Agent   ·   {mission}   ·   {agent}   ·   /agents list",
        "已授權本機分析 Agent   ·   {mission}   ·   {agent}   ·   /agents list",
        "ローカル分析を許可   ·   {mission}   ·   {agent}   ·   /agents list",
        "로컬 분석 허가됨   ·   {mission}   ·   {agent}   ·   /agents list",
        "Analista local habilitado   ·   {mission}   ·   {agent}   ·   /agents list"
    ],
    "Up to {calls} calls in one hour, including failed calls. May use paid quota." => [
        "一小时内最多调用 {calls} 次，失败也计次。可能消耗付费额度。",
        "一小時內最多調用 {calls} 次，失敗也計次。可能消耗付費額度。",
        "失敗も含めて 1 時間に最大 {calls} 回呼び出します。有料枠を消費する場合があります。",
        "실패한 호출을 포함해 한 시간에 최대 {calls}회 호출합니다. 유료 할당량이 소모될 수 있습니다.",
        "Hasta {calls} llamadas en una hora, incluidas las fallidas. Puede consumir cuota de pago."
    ],
    "{} / {model}   ·   {}/{} calls left" => [
        "{} / {model}   ·   剩余 {}/{} 次调用",
        "{} / {model}   ·   剩餘 {}/{} 次調用",
        "{} / {model}   ·   残り {}/{} 回",
        "{} / {model}   ·   호출 {}/{}회 남음",
        "{} / {model}   ·   quedan {}/{} llamadas"
    ],

    // nearby
    "Waiting for {id}" => [
        "等待 {id}",
        "等待 {id}",
        "{id} を待機中",
        "{id} 대기 중",
        "Esperando a {id}"
    ],
    "Nearby   ·   {} unpaired" => [
        "附近设备   ·   {} 台未配对",
        "附近裝置   ·   {} 台未配對",
        "近くのデバイス   ·   未ペアリング {} 台",
        "주변 기기   ·   미연결 {}대",
        "Cercanos   ·   {} sin emparejar"
    ],

    // picker
    "Set up @{}" => [
        "设置 @{}",
        "設定 @{}",
        "@{} を設定",
        "@{} 설정",
        "Configurar @{}"
    ],
    "{}  ·  current" => [
        "{}  ·  当前",
        "{}  ·  目前",
        "{}  ·  現在",
        "{}  ·  현재",
        "{}  ·  actual"
    ],
    "{} blocked" => [
        "{} 项受阻",
        "{} 項受阻",
        "{} 件がブロック中",
        "{}개 차단됨",
        "{} bloqueados"
    ],
    "{}/{} valid" => [
        "{}/{} 有效",
        "{}/{} 有效",
        "{}/{} 有効",
        "{}/{} 유효",
        "{}/{} válidos"
    ],

    // pipelines
    "Review pipeline   /   {}" => [
        "审阅流水线   /   {}",
        "審閱流水線   /   {}",
        "パイプラインを確認   /   {}",
        "파이프라인 검토   /   {}",
        "Revisar flujo   /   {}"
    ],
    "{op} pipeline   /   {id}" => [
        "{op}流水线   /   {id}",
        "{op}流水線   /   {id}",
        "パイプラインを{op}   /   {id}",
        "파이프라인 {op}   /   {id}",
        "{op} flujo   /   {id}"
    ],
    "{} / {} valid" => [
        "{} / {} 有效",
        "{} / {} 有效",
        "{} / {} 有効",
        "{} / {} 유효",
        "{} / {} válidos"
    ],
    "{} / {} stages" => [
        "{} / {} 个阶段",
        "{} / {} 個階段",
        "{} / {} ステージ",
        "{} / {} 단계",
        "{} / {} etapas"
    ],
    "{} task attempts" => [
        "{} 次任务尝试",
        "{} 次任務嘗試",
        "タスク試行 {} 回",
        "작업 시도 {}회",
        "{} intentos de tarea"
    ],
    "{} agent calls" => [
        "{} 次 Agent 调用",
        "{} 次 Agent 調用",
        "エージェント呼び出し {} 回",
        "에이전트 호출 {}회",
        "{} llamadas a agentes"
    ],
    "{}   ·   {} stages   ·   {} at once" => [
        "{}   ·   {} 个阶段   ·   最多同时运行 {} 个",
        "{}   ·   {} 個階段   ·   最多同時執行 {} 個",
        "{}   ·   {} ステージ   ·   同時 {} 件",
        "{}   ·   단계 {}개   ·   동시 {}개",
        "{}   ·   {} etapas   ·   {} a la vez"
    ],
    "At most {} and {}." => [
        "上限为 {} 和 {}。",
        "上限為 {} 和 {}。",
        "最大 {}、{}。",
        "최대 {} 및 {}.",
        "Como máximo {} y {}."
    ],
    "after {}" => [
        "等待 {} 完成",
        "等待 {} 完成",
        "{} の後",
        "{} 이후",
        "después de {}"
    ],
    "{}   ·   {deps}   ·   at most {}" => [
        "{}   ·   {deps}   ·   最多 {}",
        "{}   ·   {deps}   ·   最多 {}",
        "{}   ·   {deps}   ·   最大 {}",
        "{}   ·   {deps}   ·   최대 {}",
        "{}   ·   {deps}   ·   máximo {}"
    ],
    "{} / {} files saved here   ·   {} pending collection" => [
        "本机已保存 {} / {} 个文件   ·   {} 个待收取",
        "本機已儲存 {} / {} 個檔案   ·   {} 個待收取",
        "保存済み {} / {} ファイル   ·   未取得 {} 件",
        "이 기기에 저장한 파일 {} / {}개   ·   수집 대기 {}개",
        "{} / {} archivos guardados aquí   ·   {} por recoger"
    ],
    "{} attempts" => [
        "{} 次尝试",
        "{} 次嘗試",
        "{} 回試行",
        "시도 {}회",
        "{} intentos"
    ],
    "Question   {}   ·   {}s" => [
        "问题   {}   ·   {} 秒",
        "問題   {}   ·   {} 秒",
        "質問   {}   ·   {} 秒",
        "질문   {}   ·   {}초",
        "Pregunta   {}   ·   {} s"
    ],
    "Arguments   {}   ·   Collect {}" => [
        "参数   {}   ·   收集 {}",
        "參數   {}   ·   收集 {}",
        "引数   {}   ·   収集 {}",
        "인수   {}   ·   수집 {}",
        "Argumentos   {}   ·   Recoger {}"
    ],
    "Required SHA-256   {d}" => [
        "要求的 SHA-256   {d}",
        "要求的 SHA-256   {d}",
        "必須 SHA-256   {d}",
        "필수 SHA-256   {d}",
        "SHA-256 requerido   {d}"
    ],
    "Requires   {r}" => [
        "需要   {r}",
        "需要   {r}",
        "要件   {r}",
        "요구 사항   {r}",
        "Requisitos   {r}"
    ],
    "@{}   {}   ·   grant {}" => [
        "@{}   {}   ·   授权 {}",
        "@{}   {}   ·   授權 {}",
        "@{}   {}   ·   許可 {}",
        "@{}   {}   ·   권한 {}",
        "@{}   {}   ·   permiso {}"
    ],
    "Controller stopped   ·   /pipeline resume {id}" => [
        "控制端已停止   ·   /pipeline resume {id}",
        "控制端已停止   ·   /pipeline resume {id}",
        "コントローラー停止   ·   /pipeline resume {id}",
        "컨트롤러 중지됨   ·   /pipeline resume {id}",
        "Controlador detenido   ·   /pipeline resume {id}"
    ],
    "  Answer   {answer}" => [
        "  回答   {answer}",
        "  回答   {answer}",
        "  回答   {answer}",
        "  답변   {answer}",
        "  Respuesta   {answer}"
    ],
    "  Verified   {} bytes   ·   /pipeline read {id} {name} {output}" => [
        "  已校验   {} 字节   ·   /pipeline read {id} {name} {output}",
        "  已驗證   {} 位元組   ·   /pipeline read {id} {name} {output}",
        "  検証済み   {} バイト   ·   /pipeline read {id} {name} {output}",
        "  검증됨   {}바이트   ·   /pipeline read {id} {name} {output}",
        "  Verificado   {} bytes   ·   /pipeline read {id} {name} {output}"
    ],

    // reader
    "{}   ·   {handoffs}   ·   {total} {unit}" => [
        "{}   ·   {handoffs}   ·   {total} {unit}",
        "{}   ·   {handoffs}   ·   {total} {unit}",
        "{}   ·   {handoffs}   ·   {total} {unit}",
        "{}   ·   {handoffs}   ·   {total} {unit}",
        "{}   ·   {handoffs}   ·   {total} {unit}"
    ],
    "   ·   Skipped {reason}" => [
        "   ·   已跳过 {reason}",
        "   ·   已跳過 {reason}",
        "   ·   スキップ {reason}",
        "   ·   건너뜀 {reason}",
        "   ·   Omitido {reason}"
    ],
    "Analysis   /   {agent}" => [
        "分析   /   {agent}",
        "分析   /   {agent}",
        "分析   /   {agent}",
        "분석   /   {agent}",
        "Análisis   /   {agent}"
    ],
    "Master   /   {}" => [
        "主 Agent   /   {}",
        "主 Agent   /   {}",
        "マスター   /   {}",
        "마스터   /   {}",
        "Principal   /   {}"
    ],
    "Read   {paths}" => [
        "已读取   {paths}",
        "已讀取   {paths}",
        "読み取り   {paths}",
        "읽기   {paths}",
        "Leer   {paths}"
    ],
    "{kind}   ·   {language}   ·   {count} device(s)   ·   {samples} attempt(s) each" => [
        "{kind}   ·   {language}   ·   {count} 台设备   ·   每台 {samples} 次",
        "{kind}   ·   {language}   ·   {count} 台裝置   ·   每台 {samples} 次",
        "{kind}   ·   {language}   ·   {count} 台   ·   各 {samples} 回試行",
        "{kind}   ·   {language}   ·   기기 {count}대   ·   각 {samples}회 시도",
        "{kind}   ·   {language}   ·   {count} dispositivos   ·   {samples} intentos por dispositivo"
    ],
    "Sent for review   ·   /launch {}" => [
        "已发送审批   ·   /launch {}",
        "已傳送審批   ·   /launch {}",
        "確認を依頼済み   ·   /launch {}",
        "검토 요청 보냄   ·   /launch {}",
        "Enviado a revisión   ·   /launch {}"
    ],
    "Accepted. Use /plan {id} to recover the launch." => [
        "已接受。用 /plan {id} 恢复启动。",
        "已接受。用 /plan {id} 恢復啟動。",
        "承認済み。起動を再開するには /plan {id} を使ってください。",
        "승인되었습니다. /plan {id} 명령으로 시작을 복구하세요.",
        "Aceptado. Usa /plan {id} para recuperar el inicio."
    ],
    "Request access   ·   /request @{}" => [
        "申请授权   ·   /request @{}",
        "申請授權   ·   /request @{}",
        "アクセスを申請   ·   /request @{}",
        "접근 권한 요청   ·   /request @{}",
        "Solicitar acceso   ·   /request @{}"
    ],
    "Verified   {}   ·   {} bytes   /results" => [
        "已校验   {}   ·   {} 字节   /results",
        "已驗證   {}   ·   {} 位元組   /results",
        "検証済み   {}   ·   {} バイト   /results",
        "검증됨   {}   ·   {}바이트   /results",
        "Verificado   {}   ·   {} bytes   /results"
    ],
    "Conversation   /   {scope}" => [
        "对话   /   {scope}",
        "對話   /   {scope}",
        "会話   /   {scope}",
        "대화   /   {scope}",
        "Conversación   /   {scope}"
    ],

    // render
    "{} script request(s)   " => [
        "{} 个脚本申请   ",
        "{} 個指令碼申請   ",
        "スクリプト申請 {} 件   ",
        "스크립트 요청 {}건   ",
        "{} solicitudes de scripts   "
    ],
    "{} pairing request(s)   ·   /fleet" => [
        "{} 个配对申请   ·   /fleet",
        "{} 個配對申請   ·   /fleet",
        "ペアリング申請 {} 件   ·   /fleet",
        "페어링 요청 {}건   ·   /fleet",
        "{} solicitudes de emparejamiento   ·   /fleet"
    ],
    "   {}/{} valid" => [
        "   {}/{} 有效",
        "   {}/{} 有效",
        "   {}/{} 有効",
        "   {}/{} 유효",
        "   {}/{} válidos"
    ],
    "  +{extra} more" => [
        "  另有 {extra} 项",
        "  另有 {extra} 項",
        "  ほか {extra} 件",
        "  외 {extra}개",
        "  +{extra} más"
    ],
    "{} retried   {} failed   {} blocked" => [
        "{} 项已重试   {} 项失败   {} 项受阻",
        "{} 項已重試   {} 項失敗   {} 項受阻",
        "再試行 {}   失敗 {}   ブロック {}",
        "재시도 {}   실패 {}   차단 {}",
        "{} reintentos   {} fallos   {} bloqueos"
    ],
    "{label}   ·   top {} on @{}   ·   {} repeats each" => [
        "{label}   ·   选择前 {} 项，基准 @{}   ·   各重复 {} 次",
        "{label}   ·   選擇前 {} 項，基準 @{}   ·   各重復 {} 次",
        "{label}   ·   @{1} の上位 {0} 件   ·   各 {2} 回",
        "{label}   ·   @{1} 상위 {0}개   ·   각 {2}회 반복",
        "{label}   ·   mejores {} en @{}   ·   {} repeticiones por muestra"
    ],
    "Offline queue   {}/{} received   ·   stay connected" => [
        "离线队列   已收到 {}/{}   ·   请保持连接",
        "離線隊列   已收到 {}/{}   ·   請保持連線",
        "オフラインキュー   {}/{} 受信済み   ·   接続を維持してください",
        "오프라인 대기열   {}/{} 수신   ·   연결을 유지하세요",
        "Cola sin conexión   {}/{} recibidas   ·   mantén la conexión"
    ],
    "{} valid" => [
        "{} 有效",
        "{} 有效",
        "{} 件有効",
        "{}개 유효",
        "{} válidos"
    ],
    "   {} active" => [
        "   {} 活跃",
        "   {} 活躍",
        "   {} 件稼働中",
        "   {}개 활성",
        "   {} activos"
    ],
    "   {} attempts" => [
        "   {} 次尝试",
        "   {} 次嘗試",
        "   試行 {} 回",
        "   시도 {}회",
        "   {} intentos"
    ],
    "+ {} more devices" => [
        "另有 {} 台设备",
        "另有 {} 台裝置",
        "ほか {} 台",
        "기기 {}대 더 있음",
        "+ {} dispositivos más"
    ],
    "online · {n} grants" => [
        "在线 · {n} 项授权",
        "上線 · {n} 項授權",
        "オンライン · 許可 {n} 件",
        "온라인 · 권한 {n}개",
        "en línea · {n} permisos"
    ],
    "  {} valid   {} active" => [
        "  {} 有效   {} 活跃",
        "  {} 有效   {} 活躍",
        "  有効 {}   稼働中 {}",
        "  유효 {}   활성 {}",
        "  {} válidos   {} activos"
    ],
    "+{} more   /fleet" => [
        "另有 {} 台   /fleet",
        "另有 {} 台   /fleet",
        "ほか {} 件   /fleet",
        "외 {}개   /fleet",
        "+{} más   /fleet"
    ],
    "{} failed   {} blocked" => [
        "{} 项失败   {} 项受阻",
        "{} 項失敗   {} 項受阻",
        "失敗 {}   ブロック {}",
        "실패 {}   차단 {}",
        "{} fallos   {} bloqueos"
    ],
    "{} pending   {} retried" => [
        "{} 项待处理   {} 项已重试",
        "{} 項待處理   {} 項已重試",
        "保留 {}   再試行 {}",
        "대기 {}   재시도 {}",
        "{} pendientes   {} reintentos"
    ],
    "Controller   {state}" => [
        "控制端   {state}",
        "控制端   {state}",
        "コントローラー   {state}",
        "컨트롤러   {state}",
        "Controlador   {state}"
    ],
    "{} recorded tokens" => [
        "已记录 {} 个 Token",
        "已紀錄 {} 個 Token",
        "記録済み {} トークン",
        "기록된 토큰 {}개",
        "{} tokens registrados"
    ],
    "Pending   {} / {}" => [
        "待审批   {} / {}",
        "待審批   {} / {}",
        "保留中   {} / {}",
        "대기 중   {} / {}",
        "Pendientes   {} / {}"
    ],
    "Approved   ·   waiting for {id}" => [
        "已批准   ·   等待 {id}",
        "已批准   ·   等待 {id}",
        "承認済み   ·   {id} を待機中",
        "승인됨   ·   {id} 대기 중",
        "Aprobado   ·   esperando a {id}"
    ],
    "Pipeline   /   {id}" => [
        "流水线   /   {id}",
        "流水線   /   {id}",
        "パイプライン   /   {id}",
        "파이프라인   /   {id}",
        "Flujo   /   {id}"
    ],
    "Owner   {}" => [
        "所有者   {}",
        "所有者   {}",
        "所有者   {}",
        "소유자   {}",
        "Propietario   {}"
    ],
    "{}   /   {}   ·   {} samples   ·   {mode}" => [
        "{}   /   {}   ·   {} 个样本   ·   {mode}",
        "{}   /   {}   ·   {} 個樣本   ·   {mode}",
        "{}   /   {}   ·   {} サンプル   ·   {mode}",
        "{}   /   {}   ·   샘플 {}개   ·   {mode}",
        "{}   /   {}   ·   {} muestras   ·   {mode}"
    ],
    "{} repeats   ·   ≤{} executions   ·   {schedule}" => [
        "重复 {} 次   ·   最多执行 {} 次   ·   {schedule}",
        "重復 {} 次   ·   最多執行 {} 次   ·   {schedule}",
        "{} 回繰り返し   ·   実行 ≤{} 回   ·   {schedule}",
        "{}회 반복   ·   실행 ≤{}회   ·   {schedule}",
        "{} repeticiones   ·   ≤{} ejecuciones   ·   {schedule}"
    ],
    "Transfer   {}" => [
        "传输   {}",
        "傳輸   {}",
        "転送   {}",
        "전송   {}",
        "Transferencia   {}"
    ],
    "Rank by mean throughput on @{baseline}. Retest the top {} combinations {} times per device." => [
        "根据 @{baseline} 上的平均吞吐量排序。每台设备复测前 {} 种组合，每种 {} 次。",
        "根據 @{baseline} 上的平均吞吐量排序。每台裝置復測前 {} 種組合，每種 {} 次。",
        "@{baseline} の平均スループットで順位付けし、上位 {} 通りを各デバイスで {} 回再テストします。",
        "@{baseline} 의 평균 처리량 순으로 상위 {}개 조합을 기기마다 {}회 재시험합니다.",
        "Ordena por rendimiento medio en @{baseline}. Repite las {} mejores combinaciones {} veces por dispositivo."
    ],
    "{s}s limit" => [
        "限时 {s} 秒",
        "限時 {s} 秒",
        "上限 {s} 秒",
        "제한 {s}초",
        "límite de {s} s"
    ],
    "  Grant   expires in {expiry}m   ·   {limit}" => [
        "  授权   {expiry} 分钟后到期   ·   {limit}",
        "  授權   {expiry} 分鐘後到期   ·   {limit}",
        "  許可   あと {expiry} 分で失効   ·   {limit}",
        "  권한   {expiry}분 후 만료   ·   {limit}",
        "  Permiso   caduca en {expiry} min   ·   {limit}"
    ],
    "  Permitted files   {}" => [
        "  允许的文件   {}",
        "  允許的檔案   {}",
        "  許可されたファイル   {}",
        "  허용된 파일   {}",
        "  Archivos permitidos   {}"
    ],
    "  Snapshot   {id}" => [
        "  快照   {id}",
        "  快照   {id}",
        "  スナップショット   {id}",
        "  스냅샷   {id}",
        "  Instantánea   {id}"
    ],
    "Parallel limit   {} total   ·   {} per device" => [
        "并行上限   总计 {}   ·   每台设备 {}",
        "並行上限   總計 {}   ·   每台裝置 {}",
        "並列上限   合計 {}   ·   デバイスあたり {}",
        "병렬 한도   총 {}개   ·   기기당 {}개",
        "Límite simultáneo   {} en total   ·   {} por dispositivo"
    ],
    "Comparison baseline   @{}" => [
        "比较基准   @{}",
        "比較基準   @{}",
        "比較基準   @{}",
        "비교 기준   @{}",
        "Referencia   @{}"
    ],
    "{} devices" => [
        "{} 台设备",
        "{} 台裝置",
        "デバイス {} 台",
        "기기 {}대",
        "{} dispositivos"
    ],
    "Enter   Set up @{}   ·   Name and check   ·   Esc Skip" => [
        "Enter   设置 @{}   ·   命名并检查   ·   Esc 跳过",
        "Enter   設定 @{}   ·   命名並檢查   ·   Esc 跳過",
        "Enter   @{} の設定   ·   命名と確認   ·   Esc スキップ",
        "Enter   @{} 설정   ·   이름 지정 및 확인   ·   Esc 건너뛰기",
        "Enter   Configurar @{}   ·   Nombre y revisión   ·   Esc Omitir"
    ],
    "Enter Set up @{}   Esc Skip" => [
        "Enter 设置 @{}   Esc 跳过",
        "Enter 設定 @{}   Esc 跳過",
        "Enter @{} を設定   Esc スキップ",
        "Enter @{} 설정   Esc 건너뛰기",
        "Enter Configurar @{}   Esc Omitir"
    ],
    "Waiting for the fleet owner   ·   {seconds}s left   ·   Esc Stop waiting" => [
        "等待设备组所有者   ·   剩余 {seconds} 秒   ·   Esc 停止等待",
        "等待裝置組所有者   ·   剩餘 {seconds} 秒   ·   Esc 停止等待",
        "フリート所有者を待機中   ·   残り {seconds} 秒   ·   Esc 待機を中止",
        "플릿 소유자 대기 중   ·   {seconds}초 남음   ·   Esc 대기 중지",
        "Esperando al propietario   ·   quedan {seconds} s   ·   Esc Dejar de esperar"
    ],
    "Enter   /request @{}   ·   Script permission needed   ·   Esc Skip" => [
        "Enter   /request @{}   ·   需要脚本授权   ·   Esc 跳过",
        "Enter   /request @{}   ·   需要指令碼授權   ·   Esc 跳過",
        "Enter   /request @{}   ·   スクリプトの許可が必要です   ·   Esc スキップ",
        "Enter   /request @{}   ·   스크립트 권한 필요   ·   Esc 건너뛰기",
        "Enter   /request @{}   ·   Se requiere permiso de script   ·   Esc Omitir"
    ],

    // request
    "@{}   ·   {}   ·   1 run" => [
        "@{}   ·   {}   ·   运行 1 次",
        "@{}   ·   {}   ·   執行 1 次",
        "@{}   ·   {}   ·   実行 1 回",
        "@{}   ·   {}   ·   실행 1회",
        "@{}   ·   {}   ·   1 ejecución"
    ],
    "Check   {err}" => [
        "请检查   {err}",
        "請檢查   {err}",
        "確認   {err}",
        "확인   {err}",
        "Comprobar   {err}"
    ],
    "Worker unavailable. Use /device @{} to check the connection." => [
        "工作节点不可用。用 /device @{} 检查连接。",
        "工作節點不可用。用 /device @{} 檢查連線。",
        "ワーカーを利用できません。/device @{} で接続を確認してください。",
        "워커를 사용할 수 없습니다. /device @{} 명령으로 연결을 확인하세요.",
        "Nodo no disponible. Comprueba la conexión con /device @{}."
    ],

    // setup
    "Executable   {}" => [
        "可执行文件   {}",
        "可執行檔案   {}",
        "実行ファイル   {}",
        "실행 파일   {}",
        "Ejecutable   {}"
    ],
    "{}   ·   {} on this device" => [
        "{}   ·   本机状态为 {}",
        "{}   ·   本機狀態為 {}",
        "{}   ·   このデバイスの {}",
        "{}   ·   이 기기의 {}",
        "{}   ·   {} en este dispositivo"
    ],
    "Check {} in your shell. Custom commands are never probed or replaced." => [
        "请在终端中检查 {}。不会探测或替换自定义命令。",
        "請在終端機中檢查 {}。不會探測或替換自訂命令。",
        "シェルで {} を確認してください。カスタムコマンドの自動確認や置き換えは行いません。",
        "셸에서 {} 명령을 확인하세요. 사용자 지정 명령은 검사하거나 교체하지 않습니다.",
        "Comprueba {} en tu terminal. Nunca se prueban ni reemplazan comandos personalizados."
    ],
    "Enter   Use {} as the master agent" => [
        "Enter   将 {} 设为主 Agent",
        "Enter   將 {} 設為主 Agent",
        "Enter   {} をマスターエージェントに設定",
        "Enter   {} 사용을 마스터 에이전트로 설정",
        "Enter   Usar {} como agente principal"
    ],
    "Enter   Install via {manager}…" => [
        "Enter   使用 {manager} 安装…",
        "Enter   使用 {manager} 安裝…",
        "Enter   {manager} でインストール…",
        "Enter   {manager} 경유 설치…",
        "Enter   Instalar mediante {manager}…"
    ],
    "Enter   Review installation with {manager}" => [
        "Enter   审阅通过 {manager} 安装的操作",
        "Enter   審閱通過 {manager} 安裝的操作",
        "Enter   {manager} でのインストールを確認",
        "Enter   {manager} 설치 검토",
        "Enter   Revisar la instalación con {manager}"
    ],
    "Check {} --version in your shell, then press R." => [
        "请在终端中检查 {} --version，再按 R。",
        "請在終端機中檢查 {} --version，再按 R。",
        "シェルで {} --version を確認し、R を押してください。",
        "셸에서 {} --version 을 확인하고 R 키를 누르세요.",
        "Comprueba {} --version en tu terminal y pulsa R."
    ],
    "Version   {version}" => [
        "版本   {version}",
        "版本   {version}",
        "バージョン   {version}",
        "버전   {version}",
        "Versión   {version}"
    ],
    "CLI   {}" => [
        "CLI   {}",
        "CLI   {}",
        "CLI   {}",
        "CLI   {}",
        "CLI   {}"
    ],
    "Connection failed. {e}" => [
        "连接失败。{e}",
        "連線失敗。{e}",
        "接続に失敗しました。{e}",
        "연결 실패. {e}",
        "Falló la conexión. {e}"
    ],
    "Updating Sundancer settings for {}…" => [
        "正在更新 {} 的 Sundancer 设置…",
        "正在更新 {} 的 Sundancer 設定…",
        "{} の Sundancer 設定を更新中…",
        "{} 용 Sundancer 설정 업데이트 중…",
        "Actualizando la configuración de Sundancer para {}…"
    ],
    "Managed installation removed. Restart {}." => [
        "已移除托管安装。请重启 {}。",
        "已移除托管安裝。請重新啟動 {}。",
        "管理対象のインストールを削除しました。{} を再起動してください。",
        "관리되는 설치를 제거했습니다. {} 프로세스를 다시 시작하세요.",
        "Instalación gestionada eliminada. Reinicia {}."
    ],
    "Skill and MCP ready. Start a new {} session." => [
        "Skill 和 MCP 已就绪。请开始新的 {} 会话。",
        "Skill 和 MCP 已就緒。請開始新的 {} 工作階段。",
        "Skill と MCP の準備ができました。新しい {} セッションを開始してください。",
        "Skill 과 MCP 가 준비됐습니다. 새 {} 세션을 시작하세요.",
        "Skill y MCP listos. Inicia una nueva sesión de {}."
    ],

    // share
    "Use this order for draft parameters   {}" => [
        "请按此顺序使用草稿参数   {}",
        "請按此順序使用草稿參數   {}",
        "下書きのパラメーターはこの順序で指定   {}",
        "초안 매개변수 순서   {}",
        "Usa este orden de parámetros para el borrador   {}"
    ],
    "After verification, retest the top {} inputs {} times each. Both stages count toward this grant." => [
        "校验完成后，对前 {} 组输入各复测 {} 次。两个阶段都会占用本次授权。",
        "驗證完成後，對前 {} 組輸入各復測 {} 次。兩個階段都會佔用本次授權。",
        "検証後に上位 {} 件の入力を各 {} 回再テストします。両段階ともこの許可を消費します。",
        "검증 후 상위 {}개 입력을 각각 {}회 재시험합니다. 두 단계 모두 이 권한을 사용합니다.",
        "Tras verificar, repite las {} mejores entradas {} veces cada una. Ambas etapas consumen este permiso."
    ],
    "Source   ·   {}   ·   untrusted text" => [
        "源码   ·   {}   ·   未受信任的文本",
        "原始碼   ·   {}   ·   未受信任的文字",
        "ソース   ·   {}   ·   信頼されていないテキスト",
        "소스   ·   {}   ·   신뢰할 수 없는 텍스트",
        "Código   ·   {}   ·   texto no confiable"
    ],
    "{}   ·   Split across {} devices   ·   1 partition each" => [
        "{}   ·   分配给 {} 台设备   ·   每台运行 1 个分片",
        "{}   ·   分配給 {} 台裝置   ·   每台執行 1 個分片",
        "{}   ·   {} 台に分割   ·   各 1 区画",
        "{}   ·   기기 {}대에 분할   ·   각 1개 파티션",
        "{}   ·   reparto entre {} dispositivos   ·   1 partición por equipo"
    ],
    "{}   ·   Single script run" => [
        "{}   ·   单次脚本运行",
        "{}   ·   單次指令碼執行",
        "{}   ·   スクリプトを 1 回実行",
        "{}   ·   스크립트 한 번 실행",
        "{}   ·   una ejecución del script"
    ],
    "{n} samples per device" => [
        "每台设备 {n} 个样本",
        "每台裝置 {n} 個樣本",
        "各デバイスに {n} サンプル",
        "기기당 샘플 {n}개",
        "{n} muestras por dispositivo"
    ],
    "{}   ·   {size}   ·   Repeats {}" => [
        "{}   ·   {size}   ·   重复 {} 次",
        "{}   ·   {size}   ·   重復 {} 次",
        "{}   ·   {size}   ·   繰り返し {} 回",
        "{}   ·   {size}   ·   반복 {}회",
        "{}   ·   {size}   ·   repeticiones {}"
    ],
    "Up to {n} attempts per device" => [
        "每台设备最多尝试 {n} 次",
        "每台裝置最多嘗試 {n} 次",
        "各デバイスで最大 {n} 回試行",
        "기기당 최대 {n}회 시도",
        "Hasta {n} intentos por dispositivo"
    ],
    "{limit}   ·   {}s each   ·   grant valid for 24h" => [
        "{limit}   ·   每次限时 {} 秒   ·   授权有效期 24 小时",
        "{limit}   ·   每次限時 {} 秒   ·   授權有效期 24 小時",
        "{limit}   ·   各 {} 秒   ·   許可は 24 時間有効",
        "{limit}   ·   각 {}초   ·   권한은 24시간 유효",
        "{limit}   ·   {} s cada uno   ·   permiso válido durante 24 h"
    ],
    "Return only   {}" => [
        "仅返回   {}",
        "僅返回   {}",
        "返すファイルのみ   {}",
        "반환할 파일만   {}",
        "Devolver solo   {}"
    ],
    "Local approval   {}   ·   pool {}" => [
        "本机批准   {}   ·   资源池 {}",
        "本機批准   {}   ·   資源池 {}",
        "ローカルの許可   {}   ·   プール {}",
        "로컬 승인   {}   ·   풀 {}",
        "Aprobación local   {}   ·   grupo {}"
    ],
    "Request   {}" => [
        "申请   {}",
        "申請   {}",
        "申請   {}",
        "요청   {}",
        "Solicitud   {}"
    ],
    "@{name} unavailable. Start /node there or use /route here" => [
        "@{name} 不可用。请在对方设备上启动 /node，或在此处使用 /route",
        "@{name} 不可用。請在對方裝置上啟動 /node，或在此處使用 /route",
        "@{name} が利用できません。相手側で /node を実行するか、ここで /route を使ってください",
        "@{name} 연결 불가. 해당 기기에서 /node 를 시작하거나 여기서 /route 를 사용하세요",
        "@{name} no disponible. Inicia /node allí o usa /route aquí"
    ],
    "update Sundancer on @{name} and restart its worker" => [
        "请更新 @{name} 上的 Sundancer 并重启工作节点",
        "請更新 @{name} 上的 Sundancer 並重新啟動工作節點",
        "@{name} の Sundancer を更新してワーカーを再起動してください",
        "@{name} 기기에서 Sundancer를 업데이트하고 워커를 다시 시작하세요",
        "actualiza Sundancer en @{name} y reinicia su nodo"
    ],
    "{cpu}   ·   RAM {memory}   ·   GPU {gpu}   ·   load {load}" => [
        "{cpu}   ·   内存 {memory}   ·   GPU {gpu}   ·   负载 {load}",
        "{cpu}   ·   記憶體 {memory}   ·   GPU {gpu}   ·   負載 {load}",
        "{cpu}   ·   RAM {memory}   ·   GPU {gpu}   ·   負荷 {load}",
        "{cpu}   ·   RAM {memory}   ·   GPU {gpu}   ·   부하 {load}",
        "{cpu}   ·   RAM {memory}   ·   GPU {gpu}   ·   carga {load}"
    ],
    "{} CPUs   ·   sh {}   ·   python3 {}" => [
        "{} 个逻辑核心   ·   sh {}   ·   python3 {}",
        "{} 個邏輯核心   ·   sh {}   ·   python3 {}",
        "CPU {} 個   ·   sh {}   ·   python3 {}",
        "CPU {}개   ·   sh {}   ·   python3 {}",
        "{} CPU   ·   sh {}   ·   python3 {}"
    ],
    "@{name:<14}   ·   online   ·   {platform:<16}   ·   Sundancer {}" => [
        "@{name:<14}   ·   在线   ·   {platform:<16}   ·   Sundancer {}",
        "@{name:<14}   ·   上線   ·   {platform:<16}   ·   Sundancer {}",
        "@{name:<14}   ·   オンライン   ·   {platform:<16}   ·   Sundancer {}",
        "@{name:<14}   ·   온라인   ·   {platform:<16}   ·   Sundancer {}",
        "@{name:<14}   ·   en línea   ·   {platform:<16}   ·   Sundancer {}"
    ],
    "  {}   ·   worker pools {}" => [
        "  {}   ·   工作节点资源池 {}",
        "  {}   ·   工作節點資源池 {}",
        "  {}   ·   ワーカープール {}",
        "  {}   ·   워커 풀 {}",
        "  {}   ·   grupos de nodos {}"
    ],
    "  {hint} detected. GPU drivers and Python packages untested." => [
        "  检测到 {hint}。GPU 驱动和 Python 包尚未测试。",
        "  檢測到 {hint}。GPU 驅動和 Python 包尚未測試。",
        "  {hint} を検出。GPU ドライバーと Python パッケージは未検証です。",
        "  {hint} 감지됨. GPU 드라이버 및 Python 패키지는 확인하지 않았습니다.",
        "  {hint} detectado. No se comprobaron los controladores de GPU ni los paquetes de Python."
    ],
    "@{name:<14}   ·   unavailable   ·   {e}" => [
        "@{name:<14}   ·   不可用   ·   {e}",
        "@{name:<14}   ·   不可用   ·   {e}",
        "@{name:<14}   ·   利用不可   ·   {e}",
        "@{name:<14}   ·   사용 불가   ·   {e}",
        "@{name:<14}   ·   no disponible   ·   {e}"
    ],
    "  Start /node there. After a network change, use /route @{name} HOST:PORT." => [
        "  请在对方设备上启动 /node。如网络已变更，用 /route @{name} HOST:PORT 更新。",
        "  請在對方裝置上啟動 /node。如網路已變更，用 /route @{name} HOST:PORT 更新。",
        "  相手側で /node を実行してください。ネットワーク変更後は /route @{name} HOST:PORT を使ってください。",
        "  해당 기기에서 /node 를 시작하세요. 네트워크 변경 후 /route @{name} HOST:PORT 를 사용하세요.",
        "  Inicia /node allí. Tras un cambio de red usa /route @{name} HOST:PORT."
    ],
    "Already submitted. Use /watch {id} or /resume {id}." => [
        "已提交。用 /watch {id} 查看，或用 /resume {id} 继续。",
        "已提交。用 /watch {id} 查看，或用 /resume {id} 繼續。",
        "送信済み。/watch {id} または /resume {id} を使ってください。",
        "이미 제출했습니다. /watch {id} 또는 /resume {id} 명령을 사용하세요.",
        "Ya se envió. Usa /watch {id} o /resume {id}."
    ],
    "{error:#}. Check /sent for request {id}." => [
        "{error:#}。请在 /sent 中检查申请 {id}。",
        "{error:#}。請在 /sent 中檢查申請 {id}。",
        "{error:#}。申請 {id} は /sent で確認してください。",
        "{error:#}. /sent 에서 요청 {id} 확인.",
        "{error:#}. Consulta la solicitud {id} con /sent."
    ],
    "Already accepted. Check /pipeline {id}." => [
        "已接受。请查看 /pipeline {id}。",
        "已接受。請查看 /pipeline {id}。",
        "承認済み。/pipeline {id} を確認してください。",
        "이미 승인됐습니다. /pipeline {id} 명령으로 확인하세요.",
        "Ya aceptado. Consulta /pipeline {id}."
    ],
    "Approved {}. Waiting for the controller to start." => [
        "已批准 {}。等待控制端启动。",
        "已批准 {}。等待控制端啟動。",
        "{} を承認しました。コントローラーによる開始を待っています。",
        "{} 승인 완료. 컨트롤러 시작을 기다립니다.",
        "Se aprobó {}. Esperando a que el controlador inicie el trabajo."
    ],
    "Declined {id}. No grant issued." => [
        "已拒绝 {id}。未授予权限。",
        "已拒絕 {id}。未授予權限。",
        "{id} を拒否しました。許可は発行されていません。",
        "{id} 거부됨. 권한을 발급하지 않았습니다.",
        "Se rechazó {id}. No se concedió el permiso."
    ],
    "1 attempt   ·   @{}" => [
        "尝试 1 次   ·   @{}",
        "嘗試 1 次   ·   @{}",
        "試行 1 回   ·   @{}",
        "시도 1회   ·   @{}",
        "1 intento   ·   @{}"
    ],
    "Devices {}   ·   Samples per device {}" => [
        "设备数量 {}   ·   每台 {} 个样本",
        "裝置數量 {}   ·   每台 {} 個樣本",
        "デバイス {} 台   ·   各 {} サンプル",
        "기기 {}대   ·   기기당 샘플 {}개",
        "Dispositivos {}   ·   muestras por dispositivo {}"
    ],

    // stream
    "{name}   ·   {phase}   ·   {}s" => [
        "{name}   ·   {phase}   ·   {} 秒",
        "{name}   ·   {phase}   ·   {} 秒",
        "{name}   ·   {phase}   ·   {} 秒",
        "{name}   ·   {phase}   ·   {}초",
        "{name}   ·   {phase}   ·   {} s"
    ],

    // theme
    "Workspace theme reset. Using {}." => [
        "工作区主题已重置。当前使用 {}。",
        "工作區主題已重設。目前使用 {}。",
        "ワークスペースのテーマをリセットしました。{} を使用します。",
        "작업 공간 테마를 초기화했습니다. {} 테마를 사용합니다.",
        "Tema del espacio restablecido. Se usa {}."
    ],
    "Saved {} for this workspace." => [
        "此工作区已保存 {}。",
        "此工作區已儲存 {}。",
        "このワークスペースに {} を保存しました。",
        "이 작업 공간에 {} 설정을 저장했습니다.",
        "Se guardó {} para este espacio de trabajo."
    ],

    // node
    "Serving as {}  ·  job {}" => [
        "正在提供服务，设备 {}  ·  作业 {}",
        "正在提供服務，裝置 {}  ·  作業 {}",
        "{} として稼働中  ·  ジョブ {}",
        "{} 서비스 중  ·  작업 {}",
        "En servicio como {}  ·  trabajo {}"
    ],

    // language
    "{} handoffs" => [
        "切换 {} 次",
        "切換 {} 次",
        "引き継ぎ {} 回",
        "인계 {}회",
        "{} traspasos"
    ],

    // recovery
    "Grant coverage   {} / {} first attempts" => [
        "授权可覆盖首次执行   {} / {}",
        "授權可覆蓋首次執行   {} / {}",
        "初回実行の許可   {} / {}",
        "첫 실행 권한   {} / {}",
        "Permisos para primeros intentos   {} / {}"
    ],
    "At least {} more uses needed. Nothing started. Check /grants and request access or change targets." => [
        "至少还缺 {} 次授权。尚未启动。请检查 /grants，申请授权或调整目标。",
        "至少還缺 {} 次授權。尚未啟動。請檢查 /grants，申請授權或調整目標。",
        "あと最低 {} 回必要です。未開始です。/grants を確認し、許可を申請するか対象を変更してください。",
        "최소 {}회 더 필요합니다. 시작하지 않았습니다. /grants 를 확인해 권한을 요청하거나 대상을 바꾸세요.",
        "Faltan al menos {} usos. No se inició el trabajo. Revisa /grants y solicita acceso o cambia los destinos."
    ],
    "Preferred   @{}   ·   grant {}" => [
        "首选   @{}   ·   授权 {}",
        "首選   @{}   ·   授權 {}",
        "優先   @{}   ·   許可 {}",
        "우선   @{}   ·   권한 {}",
        "Preferido   @{}   ·   permiso {}"
    ],
    "Collecting existing results for {} completed attempts. These scripts will not run again." => [
        "正在补收 {} 次已完成执行的结果，不会重跑这些脚本。",
        "正在補收 {} 次已完成執行的結果，不會重跑這些指令碼。",
        "完了済みの {} 件から結果を再取得します。対象のスクリプトは再実行しません。",
        "완료된 시도 {}건의 결과를 다시 수집합니다. 해당 스크립트를 다시 실행하지 않습니다.",
        "Recuperando los resultados de {} intentos completados. No se volverán a ejecutar esos scripts."
    ],
    "Reconnecting in {}s" => [
        "{} 秒后重连",
        "{} 秒後重連",
        "{} 秒後に再接続",
        "{}초 후 다시 연결",
        "Reconexión en {} s"
    ],
    "Last verified {}s ago. Checking status only." => [
        "上次确认于 {} 秒前。仅查询状态。",
        "上次確認於 {} 秒前。僅查詢狀態。",
        "最終確認は {} 秒前。状態のみ確認します。",
        "{}초 전 마지막 확인. 상태만 조회합니다.",
        "Última verificación hace {} s. Solo se consulta el estado."
    ],
    "If the address changed, use /route @{} HOST:PORT." => [
        "地址变更时请用 /route @{} HOST:PORT。",
        "位址變更時請用 /route @{} HOST:PORT。",
        "アドレス変更時は /route @{} HOST:PORT を使用してください。",
        "주소가 바뀌면 /route @{} HOST:PORT 를 사용하세요.",
        "Si cambió la dirección, usa /route @{} HOST:PORT."
    ],
    "Local files   {}   ·   {} allocated   ·   {} files" => [
        "本机文件   {}   ·   占用磁盘 {}   ·   {} 个文件",
        "本機檔案   {}   ·   佔用磁盤 {}   ·   {} 個檔案",
        "ローカル   {}   ·   使用領域 {}   ·   {} ファイル",
        "로컬 파일   {}   ·   할당 {}   ·   파일 {}개",
        "Archivos locales   {}   ·   {} asignados   ·   {} archivos"
    ],
    "Results   {}   ·   Work directories   {}   ·   Snapshots   {}" => [
        "结果   {}   ·   任务工作目录   {}   ·   快照   {}",
        "結果   {}   ·   任務工作目錄   {}   ·   快照   {}",
        "結果   {}   ·   作業フォルダ   {}   ·   スナップショット   {}",
        "결과   {}   ·   작업 디렉터리   {}   ·   스냅샷   {}",
        "Resultados   {}   ·   Directorios de trabajo   {}   ·   Instantáneas   {}"
    ],
    "Partial scan   ·   {} entries skipped   ·   links excluded" => [
        "扫描范围有限   ·   已跳过 {} 项   ·   排除符号链接",
        "掃描範圍有限   ·   已跳過 {} 項   ·   排除符號連結",
        "一部のみ確認   ·   {} 件スキップ   ·   リンクを除外",
        "일부만 확인   ·   {}개 건너뜀   ·   링크 제외",
        "Exploración parcial   ·   {} elementos omitidos   ·   enlaces excluidos"
    ],
    "Last known state   ·   up to {} recent records per table" => [
        "最近记录的状态   ·   每张表最多查看最近 {} 条",
        "最近紀錄的狀態   ·   每張表最多查看最近 {} 條",
        "前回の状態   ·   テーブルごとに直近 {} 件まで",
        "마지막 상태   ·   테이블당 최근 {}개까지",
        "Último estado conocido   ·   hasta {} registros recientes por tabla"
    ],
    "Jobs   {} active   ·   {} failed or timed out   ·   {} unknown" => [
        "作业   {} 个进行中   ·   {} 个失败或超时   ·   {} 个状态不明",
        "作業   {} 個進行中   ·   {} 個失敗或逾時   ·   {} 個狀態不明",
        "ジョブ   {} 件実行中   ·   {} 件失敗または時間切れ   ·   {} 件不明",
        "작업   활성 {}개   ·   실패 또는 시간 초과 {}개   ·   알 수 없음 {}개",
        "Trabajos   {} activos   ·   {} fallidos o agotados   ·   {} desconocidos"
    ],
    "Matrix   {} failed   ·   {} blocked   ·   {} awaiting collection" => [
        "矩阵   {} 个失败   ·   {} 个受阻   ·   {} 个待补收",
        "矩陣   {} 個失敗   ·   {} 個受阻   ·   {} 個待補收",
        "行列   {} 件失敗   ·   {} 件停止   ·   {} 件回収待ち",
        "행렬   실패 {}개   ·   차단 {}개   ·   수집 대기 {}개",
        "Matriz   {} fallidos   ·   {} bloqueados   ·   {} pendientes de recogida"
    ],
    "Pipelines   {} active   ·   {} need review   ·   /activity" => [
        "流水线   {} 条进行中   ·   {} 条待核对   ·   /activity",
        "流水線   {} 條進行中   ·   {} 條待核對   ·   /activity",
        "パイプライン   {} 件実行中   ·   {} 件要確認   ·   /activity",
        "파이프라인   활성 {}개   ·   검토 필요 {}개   ·   /activity",
        "Flujos   {} activos   ·   {} por revisar   ·   /activity"
    ],
    "Pending script reviews   {}   ·   /inbox" => [
        "待审批脚本   {}   ·   /inbox",
        "待審批指令碼   {}   ·   /inbox",
        "スクリプト審査待ち   {}   ·   /inbox",
        "스크립트 검토 대기   {}   ·   /inbox",
        "Scripts por revisar   {}   ·   /inbox"
    ],
    "Saved checks   {} tasks   ·   {} approvals   ·   /tracking" => [
        "已保存的跟踪   {} 个任务   ·   {} 项审批   ·   /tracking",
        "已儲存的跟蹤   {} 個任務   ·   {} 項審批   ·   /tracking",
        "保存済みの確認   タスク {} 件   ·   承認 {} 件   ·   /tracking",
        "저장한 확인 항목   작업 {}개   ·   승인 {}개   ·   /tracking",
        "Seguimiento guardado   {} tareas   ·   {} aprobaciones   ·   /tracking"
    ],
    "Unavailable local stores   {}" => [
        "无法读取的本机存储   {}",
        "無法讀取的本機儲存   {}",
        "読み取れないローカルデータ   {}",
        "읽을 수 없는 로컬 저장소   {}",
        "Almacenes locales no disponibles   {}"
    ],
}
