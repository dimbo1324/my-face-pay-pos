package com.pos.newUI

import android.os.Build
import android.util.Log
import androidx.annotation.RequiresApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BasicAlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import com.pos.R
import com.pos.common
import com.pos.core.PayStatus
import com.pos.log
import com.pos.ui.screens.LoginScreen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlin.coroutines.resume

@RequiresApi(Build.VERSION_CODES.P)
@Composable
fun AppInit() {

    var isInitialized by remember { mutableStateOf(false) }



    if (!isInitialized) {
        val (_login, _password) = common!!.getLastLoginData()
        if (common?.core?.tmsLogin(_login, _password) == true) {
            AppState.loggedIn.value = true
        }
        isInitialized = true
    }


    if (!AppState.loggedIn.value) {
        LoginScreen(onLoginSuccess = { AppState.loggedIn.value = true })
    } else {
        MainScreen()
    }
}



object AppState {
    var loggedIn : MutableState<Boolean> = mutableStateOf(false)
    var currentScreen: MutableState<Screen> = mutableStateOf(Screen.Sale)
    var title: MutableState<String> = mutableStateOf("Terminal")

    var currentStatus : MutableState<PayStatus> = mutableStateOf(PayStatus.WAIT_FOR_CARD)
    var currentStatusText : MutableState<String> = mutableStateOf("")

    var amount : MutableState<String> = mutableStateOf("")
    var currency : MutableState<String> = mutableStateOf("")

    var passport : MutableState<String> = mutableStateOf("")
    var numberOfPayments : MutableState<String> = mutableStateOf("")
    var accountNumber : MutableState<String> = mutableStateOf("")

    var configVersion = mutableStateOf(0)

    private val dialogState: MutableState<(@Composable (onDismiss: () -> Unit) -> Unit)?> = mutableStateOf(null)


    fun refreshConfig() {
        configVersion.value += 1
    }

    fun showDialog(content: @Composable (onDismiss: () -> Unit) -> Unit) {
        dialogState.value = content
    }


    fun hideDialog() {
        dialogState.value = null
    }

    @OptIn(ExperimentalMaterial3Api::class)
    @Composable
    fun DialogHandler() {
        dialogState.value?.let { content ->
            BasicAlertDialog(onDismissRequest = { hideDialog() }) {
                content { hideDialog() }
            }
        }
    }

    fun setAppTitle(newTitle: String) {
        title.value = newTitle
    }

    fun setActiveScreen(screen: Screen) {
        currentScreen.value = screen

    }

    fun setStatus(status: PayStatus, text: String){
        currentStatus.value = status
        currentStatusText.value = text
    }

    fun setTransAmtCurr(amt: String, curr: String){
        amount.value = amt
        currency.value = curr
    }

    fun setInstallmentData( passportData: String, NoP : String, accountNum : String){
        passport.value = passportData
        numberOfPayments.value = NoP
        accountNumber.value = accountNum
    }

    fun logout(){
        common?.setLastLoginData("","")
        loggedIn.value = false
        setActiveScreen(Screen.Sale)
    }


    fun showError(text: String?){
        Log.e("POSTERMINAL",text?:"Unknown Error")
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    suspend fun showAppSelectionDialog(appList: List<String>): Int = suspendCancellableCoroutine { continuation ->
        showDialog { onDismiss ->
            AppSelectionDialog(
                title = "Select Application",
                appList = appList,
                onSelect = { index ->
                    onDismiss()
                    continuation.resume(index)
                }
            )
        }
    }


}

@Composable
fun AppSelectionDialog(
    title: String,
    appList: List<String>,
    onSelect: (Int) -> Unit
) {
    Dialog(onDismissRequest = {}) {
        Surface(
            shape = RoundedCornerShape(16.dp),
            tonalElevation = 8.dp,
            modifier = Modifier
                .wrapContentHeight()
                .wrapContentWidth()
                .padding(16.dp)
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleLarge.copy(fontSize = 20.sp),
                    modifier = Modifier.padding(bottom = 16.dp)
                )

                LazyColumn(
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                ) {
                    items(appList.size) { index ->
                        Button(
                            onClick = { onSelect(index) },
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF007AFF)),
                            elevation = ButtonDefaults.buttonElevation(8.dp)
                        ) {
                            Text(
                                text = appList[index],
                                color = Color.White,
                                fontSize = 18.sp
                            )
                        }
                    }
                }
            }
        }
    }
}


fun pay(amount: String, currency: String){
    if (amount.toDouble() == 0.0) {
        val errorText = common!!.core.getContext().getString(R.string.text_amt_err)
        common!!.showInfoScreen(errorText, true)
        return

    }
    GlobalScope.launch {
        try {
            val currList = common?.core?.getCurrencyList()
            val exponent = currList?.find { curr ->  curr.currencyName == currency }?.transCurrencyExponent ?: 0
            val amtLong = (amount.toDouble() * exponent).toLong()

            AppState.setStatus(PayStatus.WAIT_FOR_CARD,"Wait for card")
            AppState.setTransAmtCurr(amount,currency)
            AppState.setActiveScreen(Screen.Status)
            common!!.core.pay(amtLong,currency, { status, text -> AppState.setStatus(status,text) }, { applist -> AppState.showAppSelectionDialog(applist)  })

        }catch(e : Exception){
            AppState.showError(e.localizedMessage)
        }
    }
}

fun installment(amount: String, currency: String, passportData: String, paymentsCount: String, accountNumber: String){
    if (amount.toDouble() == 0.0) {
        val errorText = common!!.core.getContext().getString(R.string.text_amt_err)
        common!!.showInfoScreen(errorText, true)
        return

    }
    GlobalScope.launch {
        try {
            val currList = common?.core?.getCurrencyList()
            val exponent = currList?.find { curr ->  curr.currencyName == currency }?.transCurrencyExponent ?: 0
            val amtLong = (amount.toDouble() * exponent).toLong()

            AppState.setStatus(PayStatus.WAIT_FOR_CARD,"Wait for card")
            AppState.setTransAmtCurr(amount,currency)
            AppState.setActiveScreen(Screen.Status)
            common!!.core.installment(amtLong,currency,passportData,paymentsCount,accountNumber, { status, text -> AppState.setStatus(status,text) }, { applist -> AppState.showAppSelectionDialog(applist)  })

        }catch(e : Exception){
            AppState.showError(e.localizedMessage)
        }
    }
}


fun repayment(amount: String, currency: String, paymentsCount: String, accountNumber: String){
    if (amount.toDouble() == 0.0) {
        val errorText = common!!.core.getContext().getString(R.string.text_amt_err)
        common!!.showInfoScreen(errorText, true)
        return

    }
    GlobalScope.launch {
        try {
            val currList = common?.core?.getCurrencyList()
            val exponent = currList?.find { curr ->  curr.currencyName == currency }?.transCurrencyExponent ?: 0
            val amtLong = (amount.toDouble() * exponent).toLong()

            AppState.setStatus(PayStatus.WAIT_FOR_CARD,"Wait for card")
            AppState.setTransAmtCurr(amount,currency)
            AppState.setActiveScreen(Screen.Status)
            common!!.core.repayment(amtLong,currency,paymentsCount,accountNumber, { status, text -> AppState.setStatus(status,text) }, { applist -> AppState.showAppSelectionDialog(applist)  })

        }catch(e : Exception){
            AppState.showError(e.localizedMessage)
        }
    }
}





fun refund(amount: String, currency: String, rrn : String){
    if (rrn.length < 12) {
        val errorText = common!!.core.getContext().getString(R.string.text_rrn_err)
        common!!.showInfoScreen(errorText, true)
        return
    }
    if (amount.toDouble() == 0.0) {
        val errorText = common!!.core.getContext().getString(R.string.text_amt_err)
        common!!.showInfoScreen(errorText, true)
        return

    }

    GlobalScope.launch {
        try{


            val currList = common?.core?.getCurrencyList()
            val exponent = currList?.find { curr ->  curr.currencyName == currency }?.transCurrencyExponent ?: 0
            val amtLong = (amount.toDouble() * exponent).toLong()

            AppState.setStatus(PayStatus.WAIT_FOR_CARD,"Wait for card")
            AppState.setTransAmtCurr(amount,currency)
            AppState.setActiveScreen(Screen.Status)
            common!!.core.refund(amtLong, AppState.currency.value,rrn ,{status, text -> AppState.setStatus(status,text) }, {applist -> AppState.showAppSelectionDialog(applist) })


        }catch (e: Exception){
            AppState.showError(e.localizedMessage)
        }
    }

}

fun cancelPay(amount: String, currency: String, rrn : String, trace: Int){
    if (rrn.length < 12) {
        val errorText = common!!.core.getContext().getString(R.string.text_rrn_err)
        common!!.showInfoScreen(errorText, true)
        return
    }
    if (amount.toDouble() == 0.0) {
        val errorText = common!!.core.getContext().getString(R.string.text_amt_err)
        common!!.showInfoScreen(errorText, true)
        return

    }

    GlobalScope.launch {
        try{


            val currList = common?.core?.getCurrencyList()
            val exponent = currList?.find { curr ->  curr.currencyName == currency }?.transCurrencyExponent ?: 0
            val amtLong = (amount.toDouble() * exponent).toLong()

            AppState.setStatus(PayStatus.WAIT_FOR_CARD,"Wait for card")
            AppState.setTransAmtCurr(amount,currency)
            AppState.setActiveScreen(Screen.Status)
            common!!.core.cancelPay(amtLong, AppState.currency.value,rrn, trace ,{status, text -> AppState.setStatus(status,text) }, {applist -> AppState.showAppSelectionDialog(applist) })


        }catch (e: Exception){
            AppState.showError(e.localizedMessage)
        }
    }

}


fun cancelInstallment(amount: String, currency: String, rrn : String, trace: Int){
    if (rrn.length < 12) {
        val errorText = common!!.core.getContext().getString(R.string.text_rrn_err)
        common!!.showInfoScreen(errorText, true)
        return
    }
    if (amount.toDouble() == 0.0) {
        val errorText = common!!.core.getContext().getString(R.string.text_amt_err)
        common!!.showInfoScreen(errorText, true)
        return

    }

    GlobalScope.launch {
        try{


            val currList = common?.core?.getCurrencyList()
            val exponent = currList?.find { curr ->  curr.currencyName == currency }?.transCurrencyExponent ?: 0
            val amtLong = (amount.toDouble() * exponent).toLong()

            AppState.setStatus(PayStatus.WAIT_FOR_CARD,"Wait for card")
            AppState.setTransAmtCurr(amount,currency)
            AppState.setActiveScreen(Screen.Status)
            common!!.core.cancelInstallment(amtLong, AppState.currency.value,rrn, trace ,{status, text -> AppState.setStatus(status,text) }, {applist -> AppState.showAppSelectionDialog(applist) })


        }catch (e: Exception){
            AppState.showError(e.localizedMessage)
        }
    }

}

fun cancelRefund(amount: String, currency: String, rrn : String, trace: Int){
    if (rrn.length < 12) {
        val errorText = common!!.core.getContext().getString(R.string.text_rrn_err)
        common!!.showInfoScreen(errorText, true)
        return
    }
    if (amount.toDouble() == 0.0) {
        val errorText = common!!.core.getContext().getString(R.string.text_amt_err)
        common!!.showInfoScreen(errorText, true)
        return

    }

    GlobalScope.launch {
        try{


            val currList = common?.core?.getCurrencyList()
            val exponent = currList?.find { curr ->  curr.currencyName == currency }?.transCurrencyExponent ?: 0
            val amtLong = (amount.toDouble() * exponent).toLong()

            AppState.setStatus(PayStatus.WAIT_FOR_CARD,"Wait for card")
            AppState.setTransAmtCurr(amount,currency)
            AppState.setActiveScreen(Screen.Status)
            common!!.core.cancelRefund(amtLong, AppState.currency.value,rrn, trace ,{status, text -> AppState.setStatus(status,text) }, {applist -> AppState.showAppSelectionDialog(applist) })


        }catch (e: Exception){
            AppState.showError(e.localizedMessage)
        }
    }

}