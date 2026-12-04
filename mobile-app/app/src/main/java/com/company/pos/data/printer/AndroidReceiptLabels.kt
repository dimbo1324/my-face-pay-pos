package com.company.pos.data.printer

import android.content.Context
import android.content.res.Configuration
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.ReceiptLabels

/** The receipt's words from the app's string resources, in the language the terminal shows. */
class AndroidReceiptLabels(
    context: Context,
) {
    private val context = context.applicationContext

    fun labels(language: AppLanguage): ReceiptLabels {
        val configuration = Configuration(context.resources.configuration).apply { setLocale(language.locale) }
        val localized = context.createConfigurationContext(configuration)

        return ReceiptLabels(
            paymentByFace = localized.getString(R.string.receipt_payment_by_face),
            amount = localized.getString(R.string.receipt_amount),
            dateTime = localized.getString(R.string.receipt_date_time),
            operation = localized.getString(R.string.receipt_operation),
            demo = localized.getString(R.string.receipt_demo_marker),
            notPaymentDocument = localized.getString(R.string.receipt_not_payment_document),
        )
    }
}
