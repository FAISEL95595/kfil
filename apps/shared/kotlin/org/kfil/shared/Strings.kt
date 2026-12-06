package org.kfil.shared

import java.util.Locale

object L {
    var he: Boolean = Locale.getDefault().language.let { it == "he" || it == "iw" }

    private fun t(h: String, e: String) = if (he) h else e

    val appName get() = t("כפיל", "Kfil")
    val start get() = t("התחל סריקה", "Start scan")
    val rescan get() = t("סרוק שוב", "Scan again")
    val pause get() = t("השהה", "Pause")
    val resume get() = t("המשך", "Resume")
    val stop get() = t("עצור", "Stop")
    val folders get() = t("תיקיות לסריקה", "Folders to scan")
    val addFolder get() = t("הוסף תיקייה", "Add folder")
    val remove get() = t("הסר", "Remove")
    val level get() = t("רמת בדיקה", "Scan level")
    val kinds get() = t("סוגי קבצים", "File types")
    val results get() = t("תוצאות", "Results")
    val all get() = t("הכל", "All")
    val groups get() = t("קבוצות", "groups")
    val reclaim get() = t("אפשר לפנות", "Can free")
    val deleteSelected get() = t("העבר מסומנים לסל", "Move selected to trash")
    val keep get() = t("להשאיר", "Keep")
    val toDelete get() = t("למחיקה", "Delete")
    val open get() = t("פתח", "Open")
    val showFolder get() = t("הצג בתיקייה", "Show in folder")
    val play get() = t("נגן", "Play")
    val stopPlay get() = t("עצור", "Stop")
    val settings get() = t("הגדרות", "Settings")
    val threads get() = t("ליבות", "Cores")
    val onlyCharging get() = t("רק בזמן טעינה", "Only while charging")
    val partial get() = t("הצג התאמות חלקיות", "Show partial matches")
    val similar get() = t("הצג תמונות דומות", "Show similar photos")
    val skipSystem get() = t("דלג על תיקיות מערכת ותוכנות", "Skip system and program folders")
    val hidden get() = t("כלול תיקיות מוסתרות", "Include hidden folders")
    val preferred get() = t("תיקייה מועדפת להשארה", "Preferred folder to keep")
    val none get() = t("אין", "None")
    val files get() = t("קבצים", "files")
    val eta get() = t("נותר", "left")
    val elapsed get() = t("עבר", "elapsed")
    val estimate get() = t("זמן משוער", "Estimated time")
    val recommended get() = t("מומלץ", "recommended")
    val permission get() = t("צריך הרשאת גישה לכל הקבצים", "All-files access is required")
    val grant get() = t("אשר גישה", "Grant access")
    val moved get() = t("הועברו לסל", "Moved to trash")
    val failed get() = t("נכשל", "Failed")
    val noResults get() = t("לא נמצאו כפילויות", "No duplicates found")
    val notScanned get() = t("עוד לא נסרק", "Not scanned yet")
    val language get() = t("English", "עברית")
    val selectAll get() = t("סמן הכל לפי ההמלצה", "Select all as suggested")
    val clearAll get() = t("בטל סימון", "Clear selection")
    val confirmDelete get() = t("להעביר לסל?", "Move to trash?")
    val yes get() = t("כן", "Yes")
    val no get() = t("לא", "No")
    val noVideoDecoder get() = t("אין מפענח וידאו - וידאו ייבדק רק כקבצים זהים ולפי השמע", "No video decoder - video is compared by identical files and sound only")

    fun state(s: String) = when (s) {
        "idle" -> t("מוכן", "Ready")
        "running" -> t("פועל", "Running")
        "paused" -> t("מושהה", "Paused")
        "done" -> t("הסתיים", "Done")
        "cancelled" -> t("נעצר", "Stopped")
        "error" -> t("שגיאה", "Error")
        else -> s
    }

    fun phase(p: String) = when (p) {
        "scan" -> t("סורק קבצים", "Listing files")
        "exact" -> t("בודק קבצים זהים", "Checking identical files")
        "images" -> t("מחשב חתימות תמונה", "Reading photos")
        "audio" -> t("מחשב טביעות שמע", "Listening to audio")
        "video" -> t("קורא פריימים מסרטונים", "Reading video frames")
        "match_images" -> t("משווה תמונות", "Comparing photos")
        "match_audio" -> t("משווה שמע", "Comparing audio")
        "match_video" -> t("משווה סרטונים", "Comparing videos")
        "groups" -> t("מקבץ תוצאות", "Building results")
        else -> p
    }

    fun levelName(l: String) = when (l) {
        "Basic" -> t("בסיסית", "Basic")
        "Normal" -> t("רגילה", "Normal")
        "Full" -> t("מלאה", "Full")
        else -> l
    }

    fun levelInfo(l: String) = when (l) {
        "Basic" -> t("זהים, תמונות, שמע, וידאו כל 5 שניות", "Identical, photos, audio, video every 5 s")
        "Normal" -> t("וידאו בכל שנייה", "Video every second")
        "Full" -> t("גם גרסאות מואצות של שירים ותמונות דומות", "Also sped-up songs and similar photos")
        else -> ""
    }

    fun kind(k: String) = when (k) {
        "image" -> t("תמונות", "Photos")
        "audio" -> t("שמע", "Audio")
        "video" -> t("וידאו", "Video")
        "other" -> t("קבצים", "Files")
        else -> k
    }

    fun rel(r: String) = when (r) {
        "identical" -> t("זהה", "Identical")
        "same_image" -> t("אותה תמונה", "Same photo")
        "similar_image" -> t("תמונה דומה", "Similar photo")
        "cropped_image" -> t("גרסה חתוכה", "Cropped version")
        "same_audio" -> t("אותו שמע", "Same audio")
        "contained_audio" -> t("מוכל בקובץ ארוך", "Inside a longer file")
        "partial_audio" -> t("קטע משותף", "Shared part")
        "same_video" -> t("אותו סרטון", "Same video")
        "contained_video" -> t("מוכל בסרטון ארוך", "Inside a longer video")
        "partial_video" -> t("קטע משותף", "Shared part")
        else -> r
    }

    fun sharedFromStart(len: String) = t("$len משותפות מההתחלה", "$len shared from the start")
    fun sharedAt(len: String, here: String, there: String, keeper: Boolean) =
        if (keeper) t("$len משותפות · כאן מ-$here · בקובץ שנשמר מ-$there", "$len shared · here from $here · in the kept file from $there")
        else t("$len משותפות · כאן מ-$here · בקובץ השני מ-$there", "$len shared · here from $here · in the other file from $there")
    fun speedText(pct: String) = t("מהירות שונה ב-$pct", "Speed differs by $pct")
    val rotated get() = t("מסובב או הפוך", "Rotated or flipped")
    val theme get() = t("ערכת צבעים", "Theme")
    val themeSystem get() = t("לפי המערכת", "System")
    val themeLight get() = t("בהירה", "Light")
    val themeDark get() = t("כהה", "Dark")
    val vsKept get() = t("מול נקודת ההשוואה", "Against the reference")
    val allVsAll get() = t("כולם מול כולם", "All against all")
    val table get() = t("טבלה", "Table")
    val skipSame get() = t("דלג על קטעים זהים", "Skip identical parts")
    val syncMoment get() = t("המשך מאותו רגע", "Continue at the same moment")
    val legendSame get() = t("זהה", "Identical")
    val legendDiff get() = t("שונה או חסר", "Different or missing")
    val sharedAll get() = t("משותף לכולם", "In all files")
    val legendUnique get() = t("רק בחלק / רק כאן", "In some / only here")
    val nextDifference get() = t("להבדל הבא", "Next difference")
    val noMoreDifferences get() = t("אין עוד הבדלים", "No more differences")
    val compareToThis get() = t("השווה מול זה", "Compare against this")
    val reference get() = t("נקודת השוואה", "Reference")
    val tableHint get() = t("כמה מהקובץ שבשורה נמצא גם בקובץ שבעמודה", "How much of the row file is also in the column file")
    val chooseThis get() = t("בחר תיקייה זו", "Choose this folder")
    val up get() = t("למעלה", "Up")
    val cancel get() = t("ביטול", "Cancel")
    val mainStorage get() = t("אחסון ראשי", "Main storage")
    val sdCard get() = t("כרטיס זיכרון", "SD card")
    val downloads get() = t("הורדות", "Downloads")
    val camera get() = t("מצלמה", "Camera")
    val musicDir get() = t("מוזיקה", "Music")
    val whatsapp get() = t("וואטסאפ", "WhatsApp")
    val undo get() = t("שחזר", "Restore")
    val model get() = t("מודל לתמונות דומות", "Similar-photos model")
    val modelBuiltin get() = t("מובנה · מהיר", "Built-in · fast")
    val modelAdvanced get() = t("מתקדם · DINOv2 · מדויק יותר, איטי פי 30", "Advanced · DINOv2 · more accurate, 30x slower")
    val importFile get() = t("ייבא מקובץ", "Import file")
    val importUrl get() = t("הורד מקישור", "Download from link")
    val similarity get() = t("סף דמיון", "Similarity threshold")
    val auto get() = t("אוטומטי", "Auto")
    val modelFailed get() = t("המודל לא נטען", "Model could not be loaded")
    val download get() = t("הורד", "Download")
    val installed get() = t("מותקן", "Installed")
    val restored get() = t("שוחזרו", "Restored")
    val quarantine get() = t("תיקיית הסגר", "Quarantine folder")
    val emptyIt get() = t("רוקן", "Empty")
    val rescanHint get() = t("סרוק שוב כדי לראות אותם", "Scan again to see them")
}
