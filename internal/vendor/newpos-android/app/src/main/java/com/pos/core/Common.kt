package com.pos.core

import android.app.Dialog
import android.content.Context
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Bundle
import android.text.InputType
import android.view.View
import android.view.Window
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.RelativeLayout
import android.widget.TextView
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.fragment.app.Fragment
import androidx.navigation.NavController
import androidx.navigation.fragment.NavHostFragment
import androidx.navigation.fragment.findNavController
import com.pos.R
import com.pos.common
import com.pos.log
import com.pos.core.DI.AppLibrary
import java.security.MessageDigest
import java.util.*
import java.util.regex.Matcher
import java.util.regex.Pattern
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class Common(context: Context) {

    private val _prefs by lazy { context.getSharedPreferences("DRIVER_DATA", Context.MODE_PRIVATE) }

    @Inject
    lateinit var core: TerminalCore

    fun showInfoScreen(text: String?, isAlert : Boolean){
        log.writeLog("showInfoScreen: $text")

        if(isAlert){
            InfoScreen.hideLoading()
            InfoScreen.showInfoAlert(core.getContext(),text)
            return
        }

        if (text == null){
            InfoScreen.hideLoading()
        }else{
            InfoScreen.hideLoading()
            InfoScreen.displayInfoWithText(core.getContext(),text,false)
        }
    }

    fun showInternalError(text : String){
        log.writeLog("Internal Error: $text")

        val context = core.getContext()
        val bundle = Bundle()
        bundle.putString("Text", text)

        context as AppCompatActivity
        val topLevelHost = context.supportFragmentManager.findFragmentById(R.id.fragmentContainerView) as NavHostFragment?

        val controller = topLevelHost!!.navController
        controller.navigate(R.id.action_tabsFragment_to_errorFragment, bundle)


    }


    fun showPasswordInput(text: String, onPasswordEntered: (String) -> Unit) {
        InfoScreen.showPasswordDialog(core.getContext(), text) { password ->
            onPasswordEntered(password)
        }
    }



    private var loginSaved: String
        get() = _prefs.getString("KEY_LAST_LOGIN", "") ?: ""
        set(value) = _prefs.edit {
            putString("KEY_LAST_LOGIN", value)
        }

    private var passwordSaved: String
        get() = _prefs.getString("KEY_LAST_PWD", "") ?: ""
        set(value) = _prefs.edit {
            putString("KEY_LAST_PWD", value)
        }




    fun getLastLoginData(): Pair<String,String> {
        return Pair(loginSaved,passwordSaved)
    }

    fun setLastLoginData(login: String, password: String){
        loginSaved = login
        passwordSaved = password
    }





    fun md5(input: String): String {
        val bytes = MessageDigest.getInstance("MD5").digest(input.toByteArray())
        return bytes.joinToString("") { "%02x".format(it) }
    }

    init {
        AppLibrary.initComponent(context)
        AppLibrary.getComponent().inject(this)
    }

}

fun Bundle.showValues(): String {

    var string = "====\n"
    for (key in this.keySet()) {
        string +=  key + ":" + this[key] + "\n"
    }
    string += "===="
    return string
}

fun Button.markButtonDisable() {
    this.isEnabled = false
    //this?.setTextColor(ContextCompat.getColor(textView.context, R.color.white))
    this.background = common?.core?.let { ContextCompat.getDrawable(it.getContext(), R.drawable.common_btn_disabled) }
}

fun Button.markButtonEnable() {
    this.isEnabled = true
    //this?.setTextColor(ContextCompat.getColor(textView.context, R.color.white))
    this.background = common?.core?.let { ContextCompat.getDrawable(it.getContext(), R.drawable.common_btn) }
}

infix fun View.below(view: View) {
    (this.layoutParams as? RelativeLayout.LayoutParams)?.addRule(RelativeLayout.BELOW, view.id)
}

fun Fragment.findTopNavController() : NavController {
    val topLevelHost = requireActivity().supportFragmentManager.findFragmentById(R.id.fragmentContainerView) as NavHostFragment?
    return topLevelHost?.navController ?: findNavController()
}

fun String.trimTrailingZero(): String {
    return if (this.isNotEmpty()) {
        if (this.indexOf(".") < 0) {
            this
        } else {
            this.replace("0*$".toRegex(), "").replace("\\.$".toRegex(), "")
        }
    } else {
        this
    }
}

fun ByteArray.toHex(): String =
    joinToString(separator = "") { eachByte -> "%02X".format(eachByte) }

fun String.toBits(): BitSet {
    check(length % 2 == 0) { "Must have an even length" }
    val byteIterator = chunkedSequence(2)
        .map { it.toInt(16).toByte() }
        .iterator()
    val bits = ByteArray(length/2) {byteIterator.next()}
    return BitSet.valueOf(bits)
}

fun String.fromHex() : String {
    check(length % 2 == 0) { "Must have an even length" }
    val byteIterator = chunkedSequence(2)
        .map { it.toLong(16).toByte() }
        .iterator()
    return ByteArray(length / 2) { byteIterator.next() }.toString(Charsets.UTF_8)
}

fun String.HexToInt() : Int {
    check(length % 2 == 0) { "Must have an even length" }
    val byteIterator = chunkedSequence(2)
        .map { it.toInt(16) }
        .iterator()
    var out : Int = 0
    out +=byteIterator.next()
    return  out
}

operator fun BitSet.plusAssign(setbits: BitSet) {
    for (bit in 1..128) {
        if(isbitset(setbits, bit))
            this.set(7-((bit-1) % 8) +((bit -1)/ 8) * 8)
    }
}

operator fun BitSet.minusAssign(setbits: BitSet) {
    for (bit in 1..128) {
        if(isbitset(setbits, bit))
            this.clear(7-((bit-1) % 8) +((bit -1)/ 8) * 8)
    }
}


fun setbits(vararg bits: Int): BitSet {
    val bitmap = BitSet(127)

    for (bit in bits) {
        bitmap.set(7-((bit-1) % 8) +((bit -1)/ 8) * 8)
    }
    return bitmap
}

fun isbitset(bitmap : BitSet, bit : Int) : Boolean{
    return bitmap.get(7-((bit-1) % 8) +((bit -1)/ 8) * 8)

}



val HEXADECIMAL_PATTERN: Pattern = Pattern.compile("\\p{XDigit}+")

fun isHexadecimal(input: String): Boolean {
    val matcher: Matcher = HEXADECIMAL_PATTERN.matcher(input)
    return matcher.matches()
}




object InfoScreen{

    fun showInfoAlert(context: Context?, text: String?){
        val builder = AlertDialog.Builder(context!!)
        builder.setTitle("INFO")
        builder.setMessage(text)
        builder.setPositiveButton("OK", null)
        builder.show()
    }




    var dialog: Dialog? = null //obj
    fun displayInfoWithText(context: Context?, text: String?, cancelable: Boolean) {

        dialog = Dialog(context!!)
        dialog!!.requestWindowFeature(Window.FEATURE_NO_TITLE)
        dialog!!.setContentView(R.layout.progress_info_screen)
        dialog!!.window!!.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        dialog!!.setCancelable(cancelable)
        val textView = dialog!!.findViewById<TextView>(R.id.LoadingText)
        textView.text = text
        try {
            dialog!!.show()
        } catch (e: Exception) {
        }
    }

    fun showPasswordDialog(context: Context, text: String, onPasswordEntered: (String) -> Unit) {
        val input = EditText(context).apply {
            inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD
            hint = text
            requestFocus()
        }

        val dialog = AlertDialog.Builder(context)
            .setTitle(text)
            .setView(input)
            .setPositiveButton("OK") { dialog, _ ->
                val password = input.text.toString()
                onPasswordEntered(password)
                dialog.dismiss()
            }
            .setNegativeButton("Cancel") { dialog, _ ->
                dialog.cancel()
            }
            .create()

        dialog.setOnShowListener {

            input.post {
                input.requestFocus()

                val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
                imm.showSoftInput(input, InputMethodManager.SHOW_IMPLICIT)
            }
        }

        dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)

        dialog.show()
    }
    fun hideLoading() {
        try {
            if (dialog != null) {
                dialog!!.dismiss()
            }
        } catch (e: Exception) {
        }
    }
}