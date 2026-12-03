package com.pos.core.terminal.newpos

import android.content.Context
import android.graphics.*
import androidx.core.content.edit
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.MultiFormatWriter
import com.google.zxing.common.BitMatrix
import com.newpos.emvl2.*
import com.pos.R
import com.pos.common
import com.pos.core.*
import com.pos.core.config.Config
import com.pos.core.config.ConfigUtils
import com.pos.core.config.Currency
import com.pos.core.logger.Logger
import com.pos.core.network.TransactionData
import com.pos.core.payment.*
import com.pos.core.terminal.ITerminal
import com.pos.core.terminal.newpos.utils.AES128Util
import com.pos.core.terminal.newpos.utils.AidParam
import com.pos.core.terminal.newpos.utils.AssetsUtil
import com.pos.core.terminal.newpos.utils.ByteUtil
import com.pos.core.terminal.newpos.utils.DrlParam
import com.pos.core.terminal.newpos.utils.ISOUtil
import com.pos.core.terminal.newpos.utils.TLVUtil
import com.pos.device.SDKException
import com.pos.device.SDKManager
import com.pos.device.beeper.Beeper
import com.pos.device.config.DevConfig
import com.pos.device.icc.*
import com.pos.device.magcard.MagCardCallback
import com.pos.device.magcard.MagCardReader
import com.pos.device.magcard.MagneticCard
import com.pos.device.ped.*
import com.pos.device.picc.EmvContactlessCard
import com.pos.device.picc.MifareClassic
import com.pos.device.picc.PiccReader
import com.pos.device.picc.PiccReaderCallback
import com.pos.device.printer.PrintCanvas
import com.pos.device.printer.PrintTask
import com.pos.device.printer.Printer
import com.secure.api.PadView
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import org.dtools.ini.IniFile
import java.io.File
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.*
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume


class NewPosTerminal (
    val _log : Logger,
    private val _cfgUtils : ConfigUtils,
    private val _context : Context,
    private val _operationDB : OperationDatabase
    ) : ITerminal {


    private val KEYA_SECTOR0 = byteArrayOf(
        0xff.toByte(),
        0xff.toByte(),
        0xff.toByte(),
        0xff.toByte(),
        0xff.toByte(),
        0xff.toByte()
    )


    private val MK_INDEX = 0
    private val PIN_INDEX = 1
    private val MAC_INDEX = 2
    private val ENC_INDEX = 3



    private fun copyEMVModules() {
        _log.writeLog("copyEMVModules")
        AssetsUtil.init(_context)

            AssetsUtil.copyAssetsToData("libRuPay.so")
            AssetsUtil.copyAssetsToData("libEMVL2.so")
            AssetsUtil.copyAssetsToData("libPaypass.so")
            AssetsUtil.copyAssetsToData("libPaywave.so")
            AssetsUtil.copyAssetsToData("libJCB.so")
            AssetsUtil.copyAssetsToData("libAMEX.so")
            AssetsUtil.copyAssetsToData("libDiscover.so")
            AssetsUtil.copyAssetsToData("libQPBOC.so")
            AssetsUtil.copyAssetsToData("libEFTPOS.so")
            AssetsUtil.copyAssetsToData("libMIR.so")
            AssetsUtil.copyAssetsToData("libEmvFw.so")
            AssetsUtil.copyAssetsToData("libCPACE.so")
            AssetsUtil.copyAssetsToData("libDiscoverContact.so")
            AssetsUtil.copyAssetsToData("libEntryPoint.so")
            AssetsUtil.copyAssetsToData("libInterac.so")
            AssetsUtil.copyAssetsToData("libNSICC.so")
            AssetsUtil.copyAssetsToData("libWISE.so")


    }

    private var usercancel = false

    private var pan = ""
    private var track2 = ""
    private var expdt = 0
    private var iccdata = ""
    private var seqnum = 0
    private var servicecode = ""
    private var aid = ""
    private var applabel = ""
    private var cryptogram = ""
    private var tvr = ""
    private var tsi = ""
    private var cid = ""
    private var cvm = "NoCVM"
    private var country = ""
    private var par = ""
    private var cardtp = -1

    private var pintrans = false
    private var isFallback = false
    private var pinblock = ""


    private val emv_l2_func = EMV_L2_FUNC(_context)

    var magCardReader: MagCardReader? = null
    var iccReader: IccReader? = null
    var piccReader: PiccReader? = null
    var mEmvContactlessCard: EmvContactlessCard? = null
    var mContactCard: ContactCard? = null

    var mMifareClassic: MifareClassic? = null


    inner class CallBackHandle(val config : Config, val currencyCode: Int, operationType: OperationType, val emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null) :  EMV_L2_CallBack {
        private var AidParam : Array<AidParam?> = arrayOfNulls(100)
        private var AidCount: Int
        private var DrlParam : Array<DrlParam?> = arrayOfNulls(100)
        private var DrlCount: Int
        private val currency: Currency? = config.currencies?.find { it.currencyCode == currencyCode }
        private val transtype = when(operationType){
            OperationType.PURCHASE-> "00"
            OperationType.REFUND-> "20"
            else->"00"
        }


        override fun SetEMVProgram(): EMV_PROGRAM? {
            return null
        }

        override fun cb_hsm_aes_decrypt(
            emv_program: EMV_PROGRAM??,
            i: Int,
            bytes: ByteArray,
            i1: Int,
            bytes1: ByteArray,
            i2: Int,
            bytes2: ByteArray,
            ints: IntArray
        ): Int {
            try {
                val result =
                    AES128Util.decrypt(i, bytes1, bytes, "00000000000000000000000000000000")
                if (result != null) {
                    System.arraycopy(result, 0, bytes2, 0, result.size)
                    ints[0] = result.size
                }
            } catch (e: Exception) {
                e.printStackTrace()
                return -1
            }
            return 0
        }

        override fun cb_hsm_aes_encrypt(
            emv_program: EMV_PROGRAM??,
            i: Int,
            bytes: ByteArray,
            i1: Int,
            bytes1: ByteArray,
            i2: Int,
            bytes2: ByteArray,
            ints: IntArray
        ): Int {
            _log.writeLog( "cb_hsm_aes_encrypt")
            try {
                val result =
                    AES128Util.encrypt(i, bytes1, bytes, "00000000000000000000000000000000")
                if (result != null) {
                    System.arraycopy(result, 0, bytes2, 0, result.size)
                    ints[0] = result.size
                }
            } catch (e: Exception) {
                e.printStackTrace()
                return -1
            }
            return 0
        }

        override fun cb_hsm_rsa_public_encrypt(
            emv_program: EMV_PROGRAM??,
            bytes: ByteArray,
            i: Int,
            bytes1: ByteArray,
            i1: Int,
            bytes2: ByteArray,
            i2: Int,
            bytes3: ByteArray,
            ints: IntArray
        ): Int {
            _log.writeLog( "cb_hsm_rsa_public_encrypt")
            val result = ISOUtil.encryptData(bytes, bytes1, bytes2)
            if (result != null) {
                System.arraycopy(result, 0, bytes3, 0, result.size)
                ints[0] = result.size
                return 0
            }
            return -1
        }

        override fun cb_sys_ifd_serial_number_get(
            emv_program: EMV_PROGRAM?,
            strings: Array<String>,
            i: Int
        ) {
            _log.writeLog( "cb_sys_ifd_serial_number_get")
            val sn = DevConfig.getSN()
            strings[0] = sn
        }

        override fun cb_sys_current_time_get(emv_program: EMV_PROGRAM?, bytes: ByteArray) {
            _log.writeLog( "cb_sys_current_time_get")
            val Cutime = System.currentTimeMillis()
            val mCalendar = Calendar.getInstance()
            mCalendar.timeInMillis = Cutime
            val mYear = mCalendar[Calendar.YEAR]
            val mMonth = mCalendar[Calendar.MONTH] + 1
            val mDay = mCalendar[Calendar.DAY_OF_MONTH]
            val mHour = mCalendar[Calendar.HOUR_OF_DAY]
            val mMinuts = mCalendar[Calendar.MINUTE]
            val mSecond = mCalendar[Calendar.SECOND]
            val mWeek = mCalendar[Calendar.DAY_OF_WEEK]
            val y = ISOUtil.int2byteboth(mYear, 2)
            if (y != null) {
                bytes[0] = y[0]
                bytes[1] = y[1]
            }
            val m = ISOUtil.int2byteboth(mMonth, 1)
            if (m != null) bytes[2] = m[0]
            val d = ISOUtil.int2byteboth(mDay, 1)
            if (d != null) bytes[3] = d[0]
            val h = ISOUtil.int2byteboth(mHour, 1)
            if (h != null) bytes[4] = h[0]
            val mi = ISOUtil.int2byteboth(mMinuts, 1)
            if (mi != null) bytes[5] = mi[0]
            val s = ISOUtil.int2byteboth(mSecond, 1)
            if (s != null) bytes[6] = s[0]
        }

        override fun cb_sys_transacaction_seq_number_get(emv_program: EMV_PROGRAM?): Int {
            _log.writeLog( "cb_sys_transacaction_seq_number_get")
            return 1
        }

        override fun cb_sys_trans_amount_total_get(
            emv_program: EMV_PROGRAM?,
            bytes: ByteArray,
            i: Int,
            bytes1: ByteArray,
            i1: Int,
            amount: ByteArray
        ) {
//            _log.writeLog(
//                "cb_sys_trans_amount_total_get pan =" + ISOUtil.byte2hex(bytes) + " leng =" + i
//            )
            _log.writeLog( "bytes1 =" + ISOUtil.byte2hex(bytes1) + " leng =" + i1)
            System.arraycopy(ISOUtil.hex2byte("000000100000"), 0, amount, 0, 6)
        }

        //2.
        override fun cb_sys_break_detect(emv_program: EMV_PROGRAM?): Int {
            _log.writeLog( ">>>> cb_sys_break_detect")
            return 0
        }

        override fun cb_ct_apdu_exchange(
            emv_program: EMV_PROGRAM?,
            bytes: ByteArray,
            i: Int,
            bytes1: ByteArray,
            ints: IntArray
        ): Boolean {

            var rec : ByteArray? = if (mContactCard != null) {
                try {
                    iccReader!!.transmit(mContactCard, bytes)

                } catch (e: SDKException) {
                    e.printStackTrace()
                    null
                }
            }else{
                null
            }
            _log.writeLog( ">>>>cb_ct_apdu_exchange")
            if (rec != null) {
                //_log.writeLog( "cb_ct_apdu_exchange response=" + ISOUtil.byte2hex(rec))
                ints[0] = rec.size
                _log.writeLog( "cb_ct_apdu_exchange response len =" + ints[0])
                System.arraycopy(rec, 0, bytes1, 0, rec.size)
                return true
            }
            return false
        }

        override fun cb_cl_apdu_exchange(
            emv_program: EMV_PROGRAM?,
            bytes: ByteArray,
            i: Int,
            bytes1: ByteArray,
            ints: IntArray
        ): Int {
            _log.writeLog( ">>>>cb_cl_apdu_exchange")
            var ret = 0
            run {
                try {
                    val res = mEmvContactlessCard?.transmit(bytes)
                    val failTemp = byteArrayOf(0x11, 0x11)
                    if (res != null && res.size != 2 && Arrays.equals(res, failTemp)) {
                        ret = -1
                        _log.writeLog( "apdu response fail")
                    } else if (res == null) {
                        ret = -2
                    } else {
                        System.arraycopy(res, 0, bytes1, 0, res.size)
                        ints[0] = res.size
                        _log.writeLog(
                            "java apduresp: " + "length: " + ints[0] + " rsep " + ISOUtil.byte2hex(
                                bytes1,
                                0,
                                ints[0]
                            )
                        )
                        ret = 1
                    }
                } catch (e: SDKException) {
                    e.printStackTrace()
                }
            }
            return ret
        }

        private val apdu_recv_data = ByteArray(512)
        private var apdu_recv_len = 0

        // 1.send apdu
        override fun cb_cl_apdu_send(emv_program: EMV_PROGRAM??, bytes: ByteArray, i: Int): Int {
            _log.writeLog( "jnilog callback>>>>cb_cl_apdu_send")
            _log.writeLog( "java apducmd: " + " length: " + i + " cmd " + ISOUtil.byte2hex(bytes))
            apdu_recv_len = 0
            var ret = 0
            run {
                try {
                    val res = mEmvContactlessCard?.transmit(bytes)
                    val failTemp = byteArrayOf(0x11, 0x11)
                    if (res != null && res.size != 2 && Arrays.equals(res, failTemp)) {
                        ret = -1
                        _log.writeLog( "apdu response fail")
                    } else if (res == null) {
                        ret = -2
                    } else {
                        System.arraycopy(res, 0, apdu_recv_data, 0, res.size)
                        apdu_recv_len = res.size
                        _log.writeLog(
                            "java apduresp: length: $apdu_recv_len rsep " + ISOUtil.byte2hex(
                                apdu_recv_data,
                                0,
                                res.size
                            )
                        )
                        ret = 0 //means success
                    }
                } catch (e: SDKException) {
                    e.printStackTrace()
                }
            }
            return ret
        }

        //3.
        override fun cb_cl_apdu_resp_get(
            emv_program: EMV_PROGRAM??,
            booleans: BooleanArray,
            bytes: ByteArray,
            ints: IntArray
        ): Int {
            _log.writeLog( "jnilog callback>>>>cb_cl_apdu_resp_get")
            if (apdu_recv_len > 0) {
                System.arraycopy(apdu_recv_data, 0, bytes, 0, apdu_recv_len)
                ints[0] = apdu_recv_len
                _log.writeLog(
                    "jnilog callback>>>>cb_cl_apdu_resp_get apdu_recv_len =$apdu_recv_len"
                )
                return 0
            }
            return 1
        }

        override fun cb_kernel_param_count_get(emv_program: EMV_PROGRAM??): Int {
            _log.writeLog( "jnilog callback>>>>cb_kernel_param_count_get")
            return 0
        }

        override fun cb_kernel_param_get(
            emv_program: EMV_PROGRAM??,
            i: Int,
            bytes: ByteArray,
            bytes1: ByteArray,
            ints: IntArray
        ): Boolean {
            _log.writeLog( "jnilog callback>>>>cb_kernel_param_get")
            return false
        }

        override fun cb_app_param_count_get(emv_program: EMV_PROGRAM??): Int {
            _log.writeLog(
                "jnilog callback>>>>cb_app_param_count_get =$AidCount"
            )
            return AidCount
        }

        /***
         *
         * @param emv_program
         * @param app_index
         * @param kernel_id
         * @param trans_type
         * @param aid
         * @param aid_len
         * @param asi
         * @param app_param
         * @param app_param_len
         * @return
         */
        override fun cb_app_param_get(
            emv_program: EMV_PROGRAM??,
            app_index: Int,
            kernel_id: ByteArray,
            trans_type: ByteArray,
            aid: ByteArray,
            aid_len: IntArray,
            asi: BooleanArray,
            app_param: ByteArray,
            app_param_len: IntArray
        ): Boolean {
            _log.writeLog(
                "jnilog callback>>>>cb_app_param_get =$AidCount"
            )
            if (AidCount >= app_index) {
                val baid = AidParam[app_index]!!.GetAid() ?: return false
                //       _log.writeLog("cb_app_param_get baid="+ISOUtil.byte2hex(baid));
                aid_len[0] = baid.size
                //    _log.writeLog("cb_app_param_get aid_len="+aid_len[0]);
                asi[0] = AidParam[app_index]!!.GetAsi()
                val pparam = AidParam[app_index]!!.GetParam()
                if (pparam != null) app_param_len[0] = pparam.size else app_param_len[0] = 0
                //       _log.writeLog("cb_app_param_get app_param_len="+app_param_len[0]);
                kernel_id[0] = AidParam[app_index]!!.GetKernelid()
                trans_type[0] = AidParam[app_index]!!.GetTrantype()
                if (aid_len[0] > 0) System.arraycopy(baid, 0, aid, 0, aid_len[0])
                if (app_param_len[0] > 0) System.arraycopy(
                    pparam, 0, app_param, 0,
                    app_param_len[0]
                )
                _log.writeLog(
                   "cb_app_param_get aid [$app_index]: kernelid =" + ISOUtil.hexString(
                        byteArrayOf(
                            kernel_id[0]
                        )
                    ) + "; tran type =" + trans_type[0] +
                            ";aid =" + ISOUtil.byte2hex(
                        aid,
                        0,
                        aid_len[0]
                    ) + ";param =" + ISOUtil.byte2hex(
                        app_param, 0,
                        app_param_len[0]
                    )
                )
                return true
            }
            return false
        }

        /**
         *
         *
         * @param emv_program
         * @param rid
         * @param data_index
         * @param type
         * @param emv_public_key
         * @return
         */
        override fun cb_capk_get(
            emv_program: EMV_PROGRAM?,
            rid: ByteArray,
            data_index: Byte,
            type: Byte,
            emv_public_key: Array<EMV_PUBLIC_KEY>
        ): Boolean {
            _log.writeLog( "jnilog callback>>>>cb_capk_get[${rid.toHex()}][${"%02X".format(data_index)}]")

            val capk = config.capks?.find { it.RID == rid.toHex()  && it.publicKeyIndex == "%02X".format(data_index)} ?: return false

            val ExponentLn = capk.publicKeyExponent!!.length.div(2)
            _log.writeLog( "get ExponentLn $ExponentLn")
            val emvPublicKey = EMV_PUBLIC_KEY()
            val emv_public_key_rsa = EMV_PUBLIC_KEY_RSA()
            emv_public_key_rsa.exponentLn = ExponentLn
            val sModule = capk.publicKeyModule
            val ModuleLn = sModule!!.length.div(2)
            emv_public_key_rsa.modulusLn = ModuleLn
            val exponent = ISOUtil.hex2byte(capk.publicKeyExponent)
            emv_public_key_rsa.exponent = exponent
            val module = ISOUtil.hex2byte(sModule)
            emv_public_key_rsa.modulus = module
            emvPublicKey.keyType = EMV_ENUM.EMV_RSA
            emvPublicKey.publicKeyRsa = emv_public_key_rsa
            emv_public_key[0] = emvPublicKey

            return true

        }

        override fun cb_ipkc_revock_check(
            emv_program: EMV_PROGRAM??,
            rid: ByteArray,
            index: Byte,
            serial_num: ByteArray
        ): Boolean {
            _log.writeLog( "jnilog callback>>>>cb_ipkc_revock_check")
            return false
        }

        override fun cb_exception_file_check(
            emv_program: EMV_PROGRAM??,
            pan: ByteArray,
            pan_len: Int,
            pan_seq: ByteArray,
            pan_seq_len: Int
        ): Boolean {
            _log.writeLog( "jnilog callback>>>>cb_exception_file_check")
            return false
        }

        override fun cb_ui_display_processing(emv_program: EMV_PROGRAM??) {
            _log.writeLog( "jnilog callback>>>>cb_ui_display_processing")

            //transUI.handling("PROCESSING......");
        }

        override fun cb_ui_application_select(
            emv_program: EMV_PROGRAM??,
            contactless: Boolean,
            app_count: Int,
            kernels: ByteArray,
            aids: Array<ByteArray>,
            lables: Array<ByteArray>,
            other_tags_len: Array<IntArray>,
            other_tags: Array<ByteArray>,
            Selected: IntArray
        ): Boolean {
            _log.writeLog( "jnilog callback app's number: $app_count")
            if (aids != null) _log.writeLog( "jnilog callback " + "aids length: " + aids.size)
            if (app_count <= 0) return false
            val disp_lables = arrayOfNulls<String>(app_count)
            var applicationsList : MutableList<String> = mutableListOf()
            if (app_count > 0) {
                if (aids.size > 0) {
                    for (count in aids.indices) {
                        _log.writeLog( "other tags len =" + other_tags_len[count][0])
                        if (other_tags_len[count][0] > 0) _log.writeLog(
                             "other tags =" + ISOUtil.byte2hex(
                                other_tags[count]
                            )
                        )
                        _log.writeLog(
                             "aid byte=" + ISOUtil.byte2hex(
                                aids[count]
                            )
                        )
                        _log.writeLog(
                             "lables byte=" + ISOUtil.byte2hex(
                                lables[count]
                            )
                        )
                        _log.writeLog( "aid string=" + String(aids[count]))
                        _log.writeLog(
                             "lables string=" + String(
                                lables[count]
                            )
                        )
                        applicationsList.add(String(lables[count]))
                        disp_lables[count] = String(lables[count])
                    }
                }
            }



            val cdl = CountDownLatch(1)
            var select = -1
            GlobalScope.launch {
                select = emvAppCallback?.let { it(applicationsList) } ?: -1
                cdl.countDown()
            }
            try {
                cdl.await()
            } catch (e: InterruptedException) {
                e.printStackTrace()
            }
            //val select = 0 //=transUI.AppSelect(disp_lables,app_count);
            _log.writeLog(

                "jnilog callback transUI AppSelect: $select"
            )
            if (select >= 0) {
                //todo
                //transUI.handling(60*1000,"Continue Processing");
                Selected[0] = select
                return true
            }
            return false
        }

        override fun cb_ui_cardholder_confirm(
            emv_program: EMV_PROGRAM??,
            s: String,
            s1: String
        ): Boolean {
            _log.writeLog(
                
                "jnilog callback>>>>cb_ui_cardholder_confirm string1=$s  ;string 2 =$s1"
            )
            return true
        }

        override fun cb_ui_language_select(emv_program: EMV_PROGRAM??, s: String): Boolean {
            _log.writeLog(
                
                "jnilog callback>>>>cb_ui_language_select language =$s"
            )
            if (s == null) return false
            val count = s.length / 2
            val selection = arrayOfNulls<String>(count)
            for (icnt in 0 until count) selection[icnt] = s.substring(2 * icnt, 2 + 2 * icnt)
            //todo
            val select = 0 //=transUI.AppSelect(selection,count);
            _log.writeLog(
                
                "jnilog callback transUI AppSelect: $select"
            )
            return if (select >= 0) {
                //todo
                // transUI.handling("Continue Processing");
                true
            } else false
        }

        override fun cb_ui_credentials_check(
            emv_program: EMV_PROGRAM??,
            b: Byte,
            s: String
        ): Boolean {
            _log.writeLog( "jnilog callback>>>>cb_ui_credentials_check")
            return false
        }

        override fun cb_ped_verify_status_show(
            emv_program: EMV_PROGRAM??,
            b: Boolean,
            b1: Byte
        ): Boolean {
            offlinePinTryCnt = ISOUtil.bcd2int(b1)
            _log.writeLog(
                
                "jnilog callback>>>>cb_ped_verify_status_show verify_success =" + b + " ,pin_try_counter =" + ISOUtil.bcd2int(
                    b1
                )
            )
            return true
        }

        var offlinePinTryCnt = Int.MAX_VALUE

        init {
            _log.writeLog( "callback handle func")
            AidCount = 0
            DrlCount = 0
            load_aid_param(config)
            _log.writeLog( "callback handle func load_drl_param done")
            load_drl_param(config)
            _log.writeLog( "callback handle func load_drl_param done")

        }

        override fun cb_ped_plaintext_pin_verify(
            emv_program: EMV_PROGRAM??,
            booleans: BooleanArray,
            i: ByteArray
        ): Boolean {
            /***       booleans[0]=false;
             * i[0]=(byte)0x90;
             * i[1]=0x00;
             * return true;
             */
            _log.writeLog( "jnilog callback>>>>cb_ped_plaintext_pin_verify")
            val slot = Ped.getInstance().getIccSlot(SlotType.USER_CARD)
            val iccOfflinePinApdu = IccOfflinePinApdu()
            iccOfflinePinApdu.cla = 0x00
            iccOfflinePinApdu.ins = 0x20
            iccOfflinePinApdu.le = 0x00
            iccOfflinePinApdu.leflg = 0x00
            iccOfflinePinApdu.p1 = 0x00
            iccOfflinePinApdu.p2 = 0x80
            val padView = PadView()
            padView.titleMsg = "Secure Keyboard"
            if (offlinePinTryCnt == Int.MAX_VALUE) {
                padView.pinTips = "Please Enter Offline PIN\n"
            } else {
                padView.pinTips = "Offline Pin , Remain Time : $offlinePinTryCnt\n"
            }
            Ped.getInstance().setPinPadView(padView)
            Ped.getInstance().setPinInputViewRandom(false)
            val Errno = IntArray(1)
            val offlinepin = ByteArray(8)
            val offlinelen = intArrayOf(0)
            val cdl = CountDownLatch(1)
            Ped.getInstance().getOfflinePin(
                KeySystem.ICC_PLAIN, slot, "0,4,5,6,7,8,9,10,11,12", iccOfflinePinApdu
            ) { i, bytes ->
                _log.writeLog( "errno =$i")
                Errno[0] = i
                if (bytes != null) {
                    _log.writeLog(
                        
                        "bytes =" + ISOUtil.byte2hex(bytes)
                    )
                    System.arraycopy(bytes, 0, offlinepin, 0, bytes.size)
                    offlinelen[0] = bytes.size
                }
                cdl.countDown()
            }
            try {
                cdl.await()
            } catch (e: InterruptedException) {
                e.printStackTrace()
            }
            if (offlinepin != null && offlinelen[0] >= 2) {
                i[0] = offlinepin[offlinelen[0] - 2]
                i[1] = offlinepin[offlinelen[0] - 1]
                //           i2[0]=(char)ISOUtil.bcd2int(offlinepin,offlinepin.length-2,2);
            } else {
                i[0] = 0x00
                i[1] = 0x00
            }
            if (Errno[0] == PedRetCode.ENTER_CANCEL) {
                booleans[0] = false
                return false
            }
            if (Errno[0] == PedRetCode.NO_PIN) {
                booleans[0] = true
                i[0] = 0x90.toByte()
                i[1] = 0x00
                return true
            }
            if (Errno[0] == 0) {
                booleans[0] = false
                pintrans = true
                cvm = "Offline PIN"
                return true
            }
            return false
        }

        override fun cb_ped_encipher_pin_verify(
            emv_program: EMV_PROGRAM??,
            bytes: ByteArray,
            bytes1: ByteArray,
            i: Int,
            bytes2: ByteArray,
            i1: Int,
            booleans: BooleanArray,
            i2: ByteArray
        ): Boolean {
            /**     _log.writeLog("jnilog callback>>>>cb_ped_encipher_pin_verify");
             * booleans[0]=false;
             * i2[0]=(byte)0x90;
             * i2[1]=0x00;
             * return true;
             */
            val slot = Ped.getInstance().getIccSlot(SlotType.USER_CARD)
            val iccOfflinePinApdu = IccOfflinePinApdu()
            iccOfflinePinApdu.cla = 0x00
            iccOfflinePinApdu.ins = 0x20
            iccOfflinePinApdu.le = 0x00
            iccOfflinePinApdu.leflg = 0x00
            iccOfflinePinApdu.p1 = 0x00
            iccOfflinePinApdu.p2 = 0x88
            val rsaPinKey = RsaPinKey()
            rsaPinKey.iccrandom = bytes
            rsaPinKey.mod = bytes1
            rsaPinKey.modlen = i
            rsaPinKey.exp = bytes2
            rsaPinKey.explen = i1
            iccOfflinePinApdu.rsakey = rsaPinKey
            //set ped view
            val padView = PadView()
            padView.titleMsg = "Secure Keyboard"
            padView.pinTips = "Please enter offline PIN\n"
            Ped.getInstance().setPinPadView(padView)
            Ped.getInstance().setPinInputViewRandom(false)
            val Errno = IntArray(1)
            val offlinepin = ByteArray(2)
            val offlinelen = intArrayOf(0)
            val cdl = CountDownLatch(1)
            Ped.getInstance().getOfflinePin(
                KeySystem.ICC_CIPHER, slot, "0,4,5,6,7,8,9,10,11,12", iccOfflinePinApdu
            ) { i, bytes ->
                _log.writeLog( "onPinBlock =$i")
                Errno[0] = i
                if (bytes != null) {
                    _log.writeLog(
                        
                        "bytes =" + ISOUtil.byte2hex(bytes)
                    )
                    if (bytes.size >= 2) System.arraycopy(
                        bytes,
                        bytes.size - 2,
                        offlinepin,
                        0,
                        2
                    ) else System.arraycopy(ISOUtil.hex2byte("0000"), 0, offlinepin, 0, 2)
                    offlinelen[0] = 2
                }
                cdl.countDown()
            }
            try {
                cdl.await()
            } catch (e: InterruptedException) {
                e.printStackTrace()
            }
            if (offlinepin != null && offlinelen[0] >= 2) {
                i2[0] = offlinepin[offlinelen[0] - 2]
                i2[1] = offlinepin[offlinelen[0] - 1]
                //           i2[0]=(char)ISOUtil.bcd2int(offlinepin,offlinepin.length-2,2);
            } else {
                i2[0] = 0x00
                i2[1] = 0x00
            }
            if (Errno[0] == PedRetCode.NO_PIN) {
                booleans[0] = true
                i2[0] = 0x90.toByte()
                i2[1] = 0x00
                return true
            }
            if (Errno[0] == 0) {
                booleans[0] = false
                pintrans = true
                cvm = "Offline PIN"
                return true
            }
            return false
        }

        override fun cb_ped_online_pin_get(
            emv_program: EMV_PROGRAM??,
            s: String,
            booleans: BooleanArray,
            bytes: ByteArray
        ): Boolean {
            _log.writeLog( "jnilog callback>>>>cb_ped_online_pin_get")
            val pblock = ByteArray(16)
            val result = intArrayOf(0)
            val ped = Ped.getInstance()
            val padView = PadView()
            padView.titleMsg = "Secure Keyboard"
            padView.pinTips = "Please Enter Online PIN:"
            ped.setPinPadView(padView)
            ped.setPinInputViewRandom(false)
            val cdl = CountDownLatch(1)
            var pinCardNo: String
            if (s.length >= 12) {
                pinCardNo = s.substring(s.length - 13, s.length - 1)
                pinCardNo = ISOUtil.padleft(pinCardNo, pinCardNo.length + 4, '0')
            } else pinCardNo = ISOUtil.padleft(s, 16, '0')
            val finalPinCardNo = pinCardNo
            var expectPinlen = "0,4,5,6,7,8,9,10,11,12"
            if (booleans != null) {
                expectPinlen = if (booleans[0]) {
                    "0,4,5,6,7,8,9,10,11,12"
                } else {
                    "4,5,6,7,8,9,10,11,12"
                }
            }
            val finalexpectPinlen = expectPinlen
            object : Thread() {
                override fun run() {
                    ped.getPinBlock(
                        KeySystem.MS_DES,
                        PIN_INDEX,
                        PinBlockFormat.PIN_BLOCK_FORMAT_0,
                        finalexpectPinlen,
                        finalPinCardNo
                    ) { i, bytes ->
                        result[0] = i
                        _log.writeLog(
                            
                            "cb_ped_online_pin_get errno =$i"
                        )
                        when (i) {
                            PedRetCode.NO_PIN -> {}
                            PedRetCode.TIMEOUT -> {}
                            PedRetCode.ENTER_CANCEL -> {}
                            0 -> {                                         //listener.showMsg("get pin block: "+ISOUtil.byte2hex(bytes),Presenter.MSG_CONTENT);
                                //listener.showMsg("test pin end: true ",Presenter.MSG_RESULT);
                                System.arraycopy(bytes, 0, pblock, 0, bytes.size)
                                pinblock = pblock.toHex().take(bytes.size*2)
                                //_log.writeLog("PINBLOCK: $pinblock")
                                pintrans = true
                                cvm = "Online PIN"
                            }
                            else -> {}
                        }
                        cdl.countDown()
                    }
                }
            }.start()
            try {
                cdl.await()
            } catch (e: InterruptedException) {
                e.printStackTrace()
            }
            booleans[0] = false
            if (result[0] == PedRetCode.NO_PIN) {
                _log.writeLog( "NO_PIN,bypass")
                booleans[0] = true
                return true
            }
            if (result[0] == 0) {
                if (bytes != null && pblock != null && pblock.size > 8) System.arraycopy(
                    pblock,
                    0,
                    bytes,
                    0,
                    8
                )
                return true
            }
            return false
        }

        // 执行
        override fun cb_user_request_interface_send(
            emv_program: EMV_PROGRAM??,
            b: Byte,
            emv_ui_request_data: EMV_UI_REQUEST_DATA
        ) {
            _log.writeLog( "jnilog callback>>>>cb_user_request_interface_send")
            val statuMsg = """
             ${
                AssetsUtil.getStatus(
                    emv_ui_request_data.m_message_identifier.toInt(),
                    emv_ui_request_data.m_language_preference[0].toInt()
                )
            }
             
             """.trimIndent()
            _log.writeLog(
                
                "cb_user_request_interface_send" + "m_message_identifier= " + emv_ui_request_data.m_message_identifier + " statuMsg= " + statuMsg
            )
            //todo
            //transUI.DisplayInterface(statuMsg);
        }

        override fun cb_drl_count_get(emv_program: EMV_PROGRAM?, kernel_id: Byte, type: Int): Int {
            _log.writeLog(
                
                "jnilog callback>>>>cb_drl_count_get =$DrlCount"
            )
            return DrlCount
        }

        override fun cb_drl_get(
            emv_program: EMV_PROGRAM??,
            kernel_id: Byte,
            type: Int,
            rec_no: Int,
            param: ByteArray,
            param_len: IntArray
        ): Boolean {
            _log.writeLog(
                
                "jnilog callback>>>>cb_drl_get=$rec_no,type =$type"
            )
            if (DrlCount > 0 && rec_no >= 0 && rec_no <= DrlCount) {
                val param_data = ByteArray(1024)
                var param_data_len = 0
                if (DrlParam[rec_no]!!.GetServiceid() != null && DrlParam[rec_no]!!.GetServiceid().size > 0) {
                    param_data[param_data_len++] = 0xDF.toByte() //Serviceid
                    param_data[param_data_len++] = 0x16
                    param_data[param_data_len++] = DrlParam[rec_no]!!.GetServiceid().size.toByte()
                    System.arraycopy(
                        DrlParam[rec_no]!!.GetServiceid(),
                        0,
                        param_data,
                        param_data_len,
                        DrlParam[rec_no]!!
                            .GetServiceid().size
                    )
                    param_data_len += DrlParam[rec_no]!!.GetServiceid().size
                }
                param_data[param_data_len++] = 0xDF.toByte() //index
                param_data[param_data_len++] = 0x4E
                param_data[param_data_len++] = 0x01
                param_data[param_data_len++] = DrlParam[rec_no]!!.GetIndex()
                if (DrlParam[rec_no]!!.GetPrmacqLegacy() != null && DrlParam[rec_no]!!.GetPrmacqLegacy().size > 0) {
                    param_data[param_data_len++] = 0xDF.toByte() //PrmacqLegacy
                    param_data[param_data_len++] = 0x80.toByte()
                    param_data[param_data_len++] = 0x89.toByte()
                    param_data[param_data_len++] = 0x00
                    param_data[param_data_len++] =
                        DrlParam[rec_no]!!.GetPrmacqLegacy().size.toByte()
                    System.arraycopy(
                        DrlParam[rec_no]!!.GetPrmacqLegacy(),
                        0,
                        param_data,
                        param_data_len,
                        DrlParam[rec_no]!!
                            .GetPrmacqLegacy().size
                    )
                    param_data_len += DrlParam[rec_no]!!.GetPrmacqLegacy().size
                }
                if (DrlParam[rec_no]!!.GetKcv() != null && DrlParam[rec_no]!!.GetKcv().size > 0) {
                    param_data[param_data_len++] = 0xDF.toByte() //KCV
                    param_data[param_data_len++] = 0x80.toByte()
                    param_data[param_data_len++] = 0x89.toByte()
                    param_data[param_data_len++] = 0x01
                    param_data[param_data_len++] = DrlParam[rec_no]!!.GetKcv().size.toByte()
                    System.arraycopy(
                        DrlParam[rec_no]!!.GetKcv(),
                        0,
                        param_data,
                        param_data_len,
                        DrlParam[rec_no]!!
                            .GetKcv().size
                    )
                    param_data_len += DrlParam[rec_no]!!.GetKcv().size
                }
                if (DrlParam[rec_no]!!.GetPrmacqNoLegacy() != null && DrlParam[rec_no]!!.GetPrmacqNoLegacy().size > 0) {
                    param_data[param_data_len++] = 0xDF.toByte() //Serviceid
                    param_data[param_data_len++] = 0x48
                    param_data[param_data_len++] =
                        DrlParam[rec_no]!!.GetPrmacqNoLegacy().size.toByte()
                    System.arraycopy(
                        DrlParam[rec_no]!!.GetPrmacqNoLegacy(),
                        0,
                        param_data,
                        param_data_len,
                        DrlParam[rec_no]!!
                            .GetPrmacqNoLegacy().size
                    )
                    param_data_len += DrlParam[rec_no]!!.GetPrmacqNoLegacy().size
                }
                if (DrlParam[rec_no]!!.GetKcvNoLegacy() != null && DrlParam[rec_no]!!.GetKcvNoLegacy().size > 0) {
                    param_data[param_data_len++] = 0xDF.toByte() //Serviceid
                    param_data[param_data_len++] = 0x54
                    param_data[param_data_len++] = DrlParam[rec_no]!!.GetKcvNoLegacy().size.toByte()
                    System.arraycopy(
                        DrlParam[rec_no]!!.GetKcvNoLegacy(),
                        0,
                        param_data,
                        param_data_len,
                        DrlParam[rec_no]!!
                            .GetKcvNoLegacy().size
                    )
                    param_data_len += DrlParam[rec_no]!!.GetKcvNoLegacy().size
                }
                _log.writeLog(
                    
                    "cb_drl_get out param =" + ISOUtil.byte2hex(param_data, 0, param_data_len)
                )
                param_len[0] = param_data_len
                System.arraycopy(param_data, 0, param, 0, param_len[0])
                return true
            }
            return false
        }

        override fun cb_torn_record_send(
            emv_program: EMV_PROGRAM??,
            b: Byte,
            i: Int,
            i1: Int,
            bytes: ByteArray,
            i2: Int
        ): Boolean {
            _log.writeLog( "jnilog callback>>>>cb_torn_record_send")
            return false
        }

        override fun cb_mute_record_save(
            emv_program: EMV_PROGRAM??,
            b: Byte,
            i: Int,
            bytes: ByteArray,
            i1: Int
        ): Boolean {
            _log.writeLog( "jnilog callback>>>>cb_mute_record_save")
            return false
        }

        override fun cb_mute_record_delete(
            emv_program: EMV_PROGRAM??,
            b: Byte,
            i: Int,
            b1: Boolean
        ): Boolean {
            return false
        }

        override fun cb_dek_send(p0: EMV_PROGRAM, p1: Byte, p2: ByteArray, p3: Int): Boolean {
            return false
        }

        override fun cb_det_get(p0: EMV_PROGRAM, p1: Byte, p2: ByteArray, p3: Int): Boolean {
            return false
        }

        private fun getTagValue(
            iniFile: IniFile,
            group: String,
            key: String,
            default_value: String?
        ): String? {
            val iniSection = iniFile.getSection(group) ?: return default_value
            val iniItem = iniSection.getItem(key) ?: return default_value
            return iniItem.value
        }

        fun load_aid_param(config: Config): Boolean {
            try {



                AidParam = arrayOfNulls(config.apps?.size?.times(2) ?: 0)
                var i = 0
                config.apps?.forEach {
                    AidParam[i] = AidParam()
                    AidParam[i]!!.SetAid(ISOUtil.hex2byte(it.aid))
                    _log.writeLog("load_aid_param said=" + ISOUtil.byte2hex(AidParam[i]!!.GetAid()))
                    val kernelidBCD = ISOUtil.int2byte(ISOUtil.parseInt("0"))// EMV CONTACT
                    AidParam[i]!!.SetKernelid(kernelidBCD[0])
                    _log.writeLog("load_aid_param Kernelid=" + ISOUtil.hexString(byteArrayOf(AidParam[i]!!.GetKernelid())))
                    AidParam[i]!!.SetTrantype(ISOUtil.parseInt(transtype, 16).toByte())
                    AidParam[i]!!.SetAsi(it.appSelID == "01")

                    var sappparam = ""

                    sappparam += "9F0106303030303030" //acqid
                    if (it.appVerNumber != null && it.appVerNumber != "") sappparam += "9F09${"%02X".format(it.appVerNumber?.length?.div(2))}${it.appVerNumber}"
                    sappparam += "9F160F303030303030303030303030303030" //merchid
                    sappparam += "9F4E0130" //merchname
                    if (config.terminal?.TerminalID != null && config.terminal?.TerminalID != "") sappparam += "9F1C08${config.terminal!!.TerminalID!!.take(8).toByteArray().toHex()}"
                    if (config.terminal?.termCountryCode != null) sappparam += "9F1A02${config.terminal!!.termCountryCode!!.toString().padStart(4, '0')}"
                    if (config.terminal?.terminalType != null && config.terminal?.terminalType != "") sappparam += "9F35${"%02X".format(config.terminal!!.terminalType?.length?.div(2))}${config.terminal!!.terminalType}"
                    if (config.terminal?.termCapabilities != null && config.terminal?.termCapabilities != "") sappparam += "9F33${"%02X".format(config.terminal!!.termCapabilities?.length?.div(2))}${config.terminal!!.termCapabilities}"
                    if (config.terminal?.additionalTermCapabilities != null && config.terminal?.additionalTermCapabilities != "") sappparam += "9F40${"%02X".format(config.terminal!!.additionalTermCapabilities?.length?.div(2))}${config.terminal!!.additionalTermCapabilities}"
                    if (currency?.termFloorLimit != null && currency?.termFloorLimit != "") sappparam += "9F1B${"%02X".format(currency?.termFloorLimit?.length?.div(2))}${currency?.termFloorLimit}"
                    if (it.riskManData != null && it.riskManData != "") sappparam += "9F1D${"%02X".format(it.riskManData?.length?.div(2))}${it.riskManData}"
                    sappparam += "DF80806106000080FF8000" //kernel cfg
                    if (it.TACdenial != null && it.TACdenial != "") sappparam += "DF808020${"%02X".format(it.TACdenial?.length?.div(2))}${it.TACdenial}"
                    if (it.TACdefault != null && it.TACdefault != "") sappparam += "DF808021${"%02X".format(it.TACdefault?.length?.div(2))}${it.TACdefault}"
                    if (it.TAConline != null && it.TAConline != "") sappparam += "DF808022${"%02X".format(it.TAConline?.length?.div(2))}${it.TAConline}"
                    if (it.targetPercent != null && it.targetPercent != "") sappparam += "DF808023${"%02X".format(it.targetPercent?.length?.div(2))}${it.targetPercent}"
                    if (it.maxTargetPercent != null && it.maxTargetPercent != "") sappparam += "DF808024${"%02X".format(it.maxTargetPercent?.length?.div(2))}${it.maxTargetPercent}"
                    if (it.thresholdVal != null && it.thresholdVal != "") sappparam += "DF808025${"%02X".format(it.thresholdVal?.length?.div(2))}${it.thresholdVal}"
                    if (it.DDOLdefault != null && it.DDOLdefault != "") sappparam += "DF808026${"%02X".format(it.DDOLdefault?.length?.div(2))}${it.DDOLdefault}"
                    if (it.TDOLdefault != null && it.TDOLdefault != "") sappparam += "DF808027${"%02X".format(it.TDOLdefault?.length?.div(2))}${it.TDOLdefault}"
                    sappparam += "9F7B06000000010000"// 9F7B ??

                    AidParam[i]!!.SetParam(ISOUtil.hex2byte(sappparam))
                    i++

                    if (it.aid?.let { it1 -> isMasterCard(it1) } == true) {
                        AidParam[i] = AidParam()
                        AidParam[i]!!.SetAid(ISOUtil.hex2byte(it.aid))
                        _log.writeLog("load_aid_param said=" + ISOUtil.byte2hex(AidParam[i]!!.GetAid()))
                        val kernelidBCD = ISOUtil.int2byte(ISOUtil.parseInt("2"))// PAYPASS
                        AidParam[i]!!.SetKernelid(kernelidBCD[0])
                        _log.writeLog("load_aid_param Kernelid=" + ISOUtil.hexString(byteArrayOf(AidParam[i]!!.GetKernelid())))
                        AidParam[i]!!.SetTrantype(ISOUtil.parseInt(transtype, 16).toByte())
                        AidParam[i]!!.SetAsi(it.appSelID == "01")

                        var sappparam = ""

                        sappparam += "9F0106303030303030" //acqid
                        if (it.appVerNumber != null && it.appVerNumber != "") sappparam += "9F09${"%02X".format(it.appVerNumber?.length?.div(2))
                        }${it.appVerNumber}"
                        sappparam += "9F160F303030303030303030303030303030" //merchid
                        sappparam += "9F4E0130" //merchname
                        if (config.terminal?.MCC != null) sappparam += "9F0902${config.terminal?.MCC.toString().padStart(4, '0').take(4)}"
                        if (config.terminal?.TerminalID != null && config.terminal?.TerminalID != "") sappparam += "9F1C08${config.terminal!!.TerminalID!!.take(8).toByteArray().toHex()}"
                        if (config.terminal?.termCountryCode != null) sappparam += "9F1A02${config.terminal!!.termCountryCode!!.toString().padStart(4, '0')}"
                        if (config.terminal?.terminalType != null && config.terminal?.terminalType != "") sappparam += "9F35${"%02X".format(config.terminal!!.terminalType?.length?.div(2))}${config.terminal!!.terminalType}"
                        sappparam += "9F1E083030303030303030" //IFDSerial
                        if (config.terminal?.contactlessTermCap != null && config.terminal?.contactlessTermCap != "") sappparam += "9F33${"%02X".format(config.terminal!!.contactlessTermCap?.length?.div(2))}${config.terminal!!.contactlessTermCap}"
                        if (config.terminal?.contactlessAdditionalTermCap != null && config.terminal?.contactlessAdditionalTermCap != "") sappparam += "9F40${"%02X".format(config.terminal!!.contactlessAdditionalTermCap?.length?.div(2))}${config.terminal!!.contactlessAdditionalTermCap}"
                        if (it.riskManData != null && it.riskManData != "") sappparam += "9F1D${"%02X".format(it.riskManData?.length?.div(2))}${it.riskManData}"
                        if (currency?.DF8123 != null && currency?.DF8123 != "") sappparam += "DF8123${"%02X".format(currency?.DF8123?.length?.div(2))}${currency?.DF8123}"
                        if (currency?.DF8124 != null && currency?.DF8124 != "") sappparam += "DF8124${"%02X".format(currency?.DF8124?.length?.div(2))}${currency?.DF8124}"
                        if (currency?.DF8125 != null && currency?.DF8125 != "") sappparam += "DF8125${"%02X".format(currency?.DF8125?.length?.div(2))}${currency?.DF8125}"
                        if (currency?.DF8126 != null && currency?.DF8126 != "") sappparam += "DF8126${"%02X".format(currency?.DF8126?.length?.div(2))}${currency?.DF8126}"
                        if (it.DF8117 != null && it.DF8117 != "") sappparam += "DF8117${"%02X".format(it.DF8117?.length?.div(2))}${it.DF8117}"
                        if (it.DF8118 != null && it.DF8118 != "") sappparam += "DF8118${"%02X".format(it.DF8118?.length?.div(2))}${it.DF8118}"
                        if (it.DF8119 != null && it.DF8119 != "") sappparam += "DF8117${"%02X".format(it.DF8119?.length?.div(2))}${it.DF8119}"
                        if (it.DF811F != null && it.DF811F != "") sappparam += "DF811F${"%02X".format(it.DF811F?.length?.div(2))}${it.DF811F}"
                        if (it.DF8120 != null && it.DF8120 != "") sappparam += "DF8120${"%02X".format(it.DF8120?.length?.div(2))}${it.DF8120}"
                        if (it.DF8121 != null && it.DF8121 != "") sappparam += "DF8121${"%02X".format(it.DF8121?.length?.div(2))}${it.DF8121}"
                        if (it.DF8122 != null && it.DF8122 != "") sappparam += "DF8122${"%02X".format(it.DF8122?.length?.div(2))}${it.DF8122}"
                        //sappparam += "9F7B06000000010000"// 9F7B ??

                        AidParam[i]!!.SetParam(ISOUtil.hex2byte(sappparam))
                        i++
                    }

                    if (it.aid?.let { it1 -> isVisa(it1) } == true) {
                        AidParam[i] = AidParam()
                        AidParam[i]!!.SetAid(ISOUtil.hex2byte(it.aid))
                        _log.writeLog("load_aid_param said=" + ISOUtil.byte2hex(AidParam[i]!!.GetAid()))
                        val kernelidBCD = ISOUtil.int2byte(ISOUtil.parseInt("3"))// PAYWAVE
                        AidParam[i]!!.SetKernelid(kernelidBCD[0])
                        _log.writeLog("load_aid_param Kernelid=" + ISOUtil.hexString(byteArrayOf(AidParam[i]!!.GetKernelid())))
                        AidParam[i]!!.SetTrantype(ISOUtil.parseInt(transtype, 16).toByte())
                        AidParam[i]!!.SetAsi(it.appSelID == "01")

                        var sappparam = ""

                        sappparam += "9F0106303030303030" //acqid
                        if (it.appVerNumber != null && it.appVerNumber != "") sappparam += "9F09${"%02X".format(it.appVerNumber?.length?.div(2))}${it.appVerNumber}"
                        sappparam += "9F160F303030303030303030303030303030" //merchid
                        sappparam += "9F4E0130" //merchname
                        if (config.terminal?.MCC != null) sappparam += "9F0902${config.terminal?.MCC.toString().padStart(4, '0').take(4)}"
                        if (config.terminal?.TerminalID != null && config.terminal?.TerminalID != "") sappparam += "9F1C08${config.terminal!!.TerminalID!!.take(8).toByteArray().toHex()}"
                        if (config.terminal?.termCountryCode != null) sappparam += "9F1A02${config.terminal!!.termCountryCode!!.toString().padStart(4, '0')}"
                        if (config.terminal?.terminalType != null && config.terminal?.terminalType != "") sappparam += "9F35${"%02X".format(config.terminal!!.terminalType?.length?.div(2))}${config.terminal!!.terminalType}"
                        sappparam += "9F1E083030303030303030" //IFDSerial
                        if (currency?.termFloorLimit != null && currency?.termFloorLimit != "") sappparam += "9F1B${"%02X".format(currency?.termFloorLimit?.length?.div(2))}${currency?.termFloorLimit}"
                        sappparam += "DF808061030780F8" //kernel cfg
                        if (it.TTQ != null && it.TTQ != "") sappparam += "9F66${"%02X".format(it.TTQ?.length?.div(2))}${it.TTQ}"
                        if (currency?.contactlessTransLimit != null && currency?.contactlessTransLimit != "") sappparam += "DF80802A${"%02X".format(currency?.contactlessTransLimit?.length?.div(2))}${currency?.contactlessTransLimit}"
                        if (currency?.contactlessOfflineFloorLimit != null && currency?.contactlessOfflineFloorLimit != "") sappparam += "DF80802B${"%02X".format(currency?.contactlessOfflineFloorLimit?.length?.div(2))}${currency?.contactlessOfflineFloorLimit}"
                        if (currency?.contactlessExecuteCVMLimit != null && currency?.contactlessExecuteCVMLimit != "") sappparam += "DF80802C${"%02X".format(currency?.contactlessExecuteCVMLimit?.length?.div(2))}${currency?.contactlessExecuteCVMLimit}"
                        //sappparam += "9F7B06000000010000"// 9F7B ??

                        AidParam[i]!!.SetParam(ISOUtil.hex2byte(sappparam))
                        i++
                    }

                    if (it.aid?.let { it1 -> isMIR(it1) } == true) {
                        AidParam[i] = AidParam()
                        AidParam[i]!!.SetAid(ISOUtil.hex2byte(it.aid))
                        _log.writeLog("load_aid_param said=" + ISOUtil.byte2hex(AidParam[i]!!.GetAid()))
                        val kernelidBCD = ISOUtil.hex2byte("F8")// MIR
                        AidParam[i]!!.SetKernelid(kernelidBCD[0])
                        _log.writeLog("load_aid_param Kernelid=" + ISOUtil.hexString(byteArrayOf(AidParam[i]!!.GetKernelid())))
                        AidParam[i]!!.SetTrantype(ISOUtil.parseInt(transtype, 16).toByte())
                        AidParam[i]!!.SetAsi(it.appSelID == "01")

                        var sappparam = ""

                        sappparam += "9F0106303030303030" //acqid
                        if (it.appVerNumber != null && it.appVerNumber != "") sappparam += "9F09${"%02X".format(it.appVerNumber?.length?.div(2))}${it.appVerNumber}"
                        sappparam += "9F160F303030303030303030303030303030" //merchid
                        sappparam += "9F4E0130" //merchname
                        if (config.terminal?.MCC != null) sappparam += "9F0902${config.terminal?.MCC.toString().padStart(4, '0').take(4)}"
                        if (config.terminal?.TerminalID != null && config.terminal?.TerminalID != "") sappparam += "9F1C08${config.terminal!!.TerminalID!!.take(8).toByteArray().toHex()}"
                        if (config.terminal?.termCountryCode != null) sappparam += "9F1A02${config.terminal!!.termCountryCode!!.toString().padStart(4, '0')}"
                        if (config.terminal?.terminalType != null && config.terminal?.terminalType != "") sappparam += "9F35${"%02X".format(config.terminal!!.terminalType?.length?.div(2))}${config.terminal!!.terminalType}"
                        sappparam += "DF80806106000080FF8000" //kernel cfg
                        if (it.contactlessTACdenial != null && it.contactlessTACdenial != "") sappparam += "DF808020${"%02X".format(it.contactlessTACdenial?.length?.div(2))}${it.contactlessTACdenial}"
                        if (it.contactlessTACdefault != null && it.contactlessTACdefault != "") sappparam += "DF808021${"%02X".format(it.contactlessTACdefault?.length?.div(2))}${it.contactlessTACdefault}"
                        if (it.contactlessTAConline != null && it.contactlessTAConline != "") sappparam += "DF808022${"%02X".format(it.contactlessTAConline?.length?.div(2))}${it.contactlessTAConline}"
                        if (it.targetPercent != null && it.targetPercent != "") sappparam += "DF808023${"%02X".format(it.targetPercent?.length?.div(2))}${it.targetPercent}"
                        if (it.maxTargetPercent != null && it.maxTargetPercent != "") sappparam += "DF808024${"%02X".format(it.maxTargetPercent?.length?.div(2))}${it.maxTargetPercent}"
                        if (it.thresholdVal != null && it.thresholdVal != "") sappparam += "DF808025${"%02X".format(it.thresholdVal?.length?.div(2))}${it.thresholdVal}"
                        if (it.DDOLdefault != null && it.DDOLdefault != "") sappparam += "DF808026${"%02X".format(it.DDOLdefault?.length?.div(2))}${it.DDOLdefault}"
                        if (it.TDOLdefault != null && it.TDOLdefault != "") sappparam += "DF808027${"%02X".format(it.TDOLdefault?.length?.div(2))}${it.TDOLdefault}"
                        sappparam += "9F7B06000000010000"// 9F7B ??
                        if (currency?.contactlessOfflineFloorLimit!= null && currency?.contactlessOfflineFloorLimit != "") sappparam += "DF51${"%02X".format(currency?.contactlessOfflineFloorLimit?.length?.div(2))}${currency?.contactlessOfflineFloorLimit}"
                        if (it.DF55!= null && it.DF55 != "") sappparam += "DF55${"%02X".format(it.DF55?.length?.div(2))}${it.DF55}"
                        if (currency?.DF52 != null && currency?.DF52 != "") sappparam += "DF52${"%02X".format(currency?.DF52?.length?.div(2))}${currency?.DF52}"
                        if (currency?.DF53!= null && currency?.DF53 != "") sappparam += "DF53${"%02X".format(currency?.DF53?.length?.div(2))}${currency?.DF53}"
                        if (currency?.DF54!= null && currency?.DF54 != "") sappparam += "DF54${"%02X".format(currency?.DF54?.length?.div(2))}${currency?.DF54}"
                        if (currency?.DF78!= null && currency?.DF78 != "") sappparam += "DF78${"%02X".format(currency?.DF78?.length?.div(2))}${currency?.DF78}"

                        AidParam[i]!!.SetParam(ISOUtil.hex2byte(sappparam))
                        i++
                    }

                }
                AidCount = i
                return true
            }catch (e: Exception){
                e.printStackTrace()
                return false
            }

        }

        fun load_drl_param(config: Config): Boolean {
            DrlCount = 0
            return true
//            val iniFile: IniFile = BasicIniFile()
//            val file = File(filepath)
//            val rad = IniFileReader(iniFile, file)
//            try {
//                //读取item
//                rad.read()
//                val count = getTagValue(iniFile, "COUNT", "COUNT", "0") ?: return false
//                val total = ISOUtil.parseInt(count)
//                _log.writeLog( "drl total =$total")
//                DrlCount = total
//                DrlParam = arrayOfNulls(total)
//                for (icnt in 0 until total) {
//                    val index_str = "" + (icnt + 1)
//                    _log.writeLog( "index str =$icnt")
//                    val sServiceID = getTagValue(iniFile, index_str, "SERVICE ID", null)
//                    _log.writeLog(
//
//                        "load_drl_param SERVICE ID=$sServiceID"
//                    )
//                    val sIndex = getTagValue(iniFile, index_str, "INDEX", null)
//                    _log.writeLog( "load_drl_param INDEX=$sIndex")
//                    val sPrmacqlegacy = getTagValue(iniFile, index_str, "PRMACQ LEGACY", null)
//                    _log.writeLog(
//
//                        "load_drl_param said  Prmacqlegacy =$sPrmacqlegacy"
//                    )
//                    val sKcv = getTagValue(iniFile, index_str, "KCV", null)
//                    _log.writeLog( "load_drl_param said  KCV =$sKcv")
//                    val sPrmacqnolegacy = getTagValue(iniFile, index_str, "PRMACQ NO LEGACY", null)
//                    _log.writeLog(
//
//                        "load_drl_param said  sPrmacqnolegacy =$sPrmacqnolegacy"
//                    )
//                    val sKcvNolegacy = getTagValue(iniFile, index_str, "KCV NO LEGACY", null)
//                    _log.writeLog(
//
//                        "load_drl_param said  sKcvNolegacy =$sKcvNolegacy"
//                    )
//                    DrlParam[icnt] = DrlParam()
//                    DrlParam[icnt]!!.SetServiceid(ISOUtil.hex2byte(sServiceID))
//                    DrlParam[icnt]!!.SetIndex(ISOUtil.parseInt(sIndex, 10).toByte())
//                    DrlParam[icnt]!!.SetPrmacqLegacy(ISOUtil.hex2byte(sPrmacqlegacy))
//                    DrlParam[icnt]!!.SetKcv(ISOUtil.hex2byte(sKcv))
//                    DrlParam[icnt]!!.SetPrmacqNoLegacy(ISOUtil.hex2byte(sPrmacqnolegacy))
//                    DrlParam[icnt]!!.SetKcvNoLegacy(ISOUtil.hex2byte(sKcvNolegacy))
//                }
//                return true
//            } catch (e: IOException) {
//                e.printStackTrace()
//            }
//            return false
        }

    }
    var CallBack : EMV_L2_CallBack? = null
    
    init{
        _log.writeLog("NEWPOS INIT START")

        copyEMVModules()

        SDKManager.init(_context) {
            _log.writeLog("init->success")
        }


        _log.writeLog("NEWPOS INIT END")
    }


    fun initTrans(config: Config, currencyCode: Int, amount: Long, tranType: OperationType,  emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null) : Int{

        usercancel = false
        pan = ""
        track2 = ""
        expdt = 0
        iccdata = ""
        seqnum = 0
        servicecode = ""
        aid = ""
        applabel = ""
        cryptogram = ""
        tvr = ""
        tsi = ""
        cid = ""
        cvm = "NoCVM"
        country = ""
        par = ""
        cardtp = -1

        pintrans = false
        isFallback = false
        pinblock  = ""

        var result = 0

        val path = _context.filesDir.path + "/"
        val modules = arrayOf(
            path + "libRuPay.so",
            path + "libAMEX.so",
            path + "libDiscover.so",
            path + "libEFTPOS.so",
            path + "libEMVL2.so",
            path + "libJCB.so",
            path + "libPaywave.so",
            path + "libPaypass.so",
            path + "libQPBOC.so",
            path + "libMIR.so",
            //path + "libCPACE.so",
            //path + "libDiscoverContact.so",
            //path + "libEmvFw.so",
            //path + "libEntryPoint.so",
            //path + "libInterac.so",
           // path + "libNSICC.so",
           // path + "libWISE.so",
        )
        val libname = arrayOf(
            "rupay",
            "amex",
            "discover",
            "eftpos",
            "emv",
            "jcb",
            "paywave",
            "paypass",
            "qpboc",
            "mir"
        )


        var retbool = EMV_L2_FUNC.EmvInit()
        _log.writeLog("enter EMV_L2_FUNC EmvInit retbool=$retbool")

        _log.writeLog("enter CallBackHandle")

        _log.writeLog("enter EMV_L2_FUNC CallBackHandle")

        CallBack = CallBackHandle(config, currencyCode, tranType,emvAppCallback)
        retbool = emv_l2_func.EmvFwInit(CallBack, false) //true/false->open/close log

        _log.writeLog("EmvFwInit =$retbool")
        emv_l2_func.EmvLoadSysparam(1)
        _log.writeLog("EmvLoadSysparam")
        retbool = emv_l2_func.EmvLoadKernel(modules, libname)
        _log.writeLog("EmvLoadKernel =$retbool")

        result = emv_l2_func.EmvCmdCardTypeSet(1)

        if(result != 0){
            _log.writeLog("Load kernel failure")
            return result
        }



        emv_l2_func.EmvInitTransaction(true, true, 0xFF.toByte())
        _log.writeLog("enter EmvInitTransaction")


        val trans_data = ByteArray(32)
        var trans_data_len = 0
        trans_data[trans_data_len++] = 0x9C.toByte() //transaction type

        trans_data[trans_data_len++] = 0x01
        when(tranType){
            OperationType.PURCHASE->{
                trans_data[trans_data_len++] = EMV_ENUM.EMV_TRANS_PURCHASE //(byte)0x83;// trans_types[0];//for sale
            }
            OperationType.REFUND->{
                trans_data[trans_data_len++] = EMV_ENUM.EMV_TRANS_REFUND
            }
            else->{
                trans_data[trans_data_len++] = EMV_ENUM.EMV_TRANS_PURCHASE
            }
        }



        trans_data[trans_data_len++] = 0x9F.toByte() //transaction amount

        trans_data[trans_data_len++] = 0x02
        trans_data[trans_data_len++] = 0x06


        val amt = ISOUtil.str2bcd(amount.toString(), true)
        System.arraycopy(amt, 0, trans_data, trans_data_len + 6 - amt.size, amt.size)
        trans_data_len += 6

        trans_data[trans_data_len++] = 0x9F.toByte() //transaction other amount

        trans_data[trans_data_len++] = 0x03
        trans_data[trans_data_len++] = 0x06

        val otheramount = ISOUtil.str2bcd(0.toString(), false)
        System.arraycopy(otheramount, 0, trans_data, trans_data_len, otheramount.size)
        trans_data_len += 6


        trans_data[trans_data_len++] = 0x5F.toByte() //transaction currency code

        trans_data[trans_data_len++] = 0x2A
        trans_data[trans_data_len++] = 0x02
        val tranCode = ISOUtil.str2bcd(currencyCode.toString().padStart(4,'0'), false)
        System.arraycopy(tranCode, 0, trans_data, trans_data_len, 2)
        trans_data_len += 2

        _log.writeLog("set transaction data: ${ISOUtil.byte2hex(trans_data)} length: $trans_data_len" )
        val pre_ret = emv_l2_func.EmvEpPreTransaction(trans_data, trans_data_len, false)

        _log.writeLog("EmvEpPreTransaction =$pre_ret")


        return pre_ret
    }


    fun stopMAG() {
        try {
            if (magCardReader != null) {
                magCardReader!!.stopSearchCard()
            }
        } catch (e: SDKException) {
            e.printStackTrace()
        }
    }

    fun stopICC() {
        if (iccReader != null) {
            try {
                iccReader!!.stopSearchCard()
            } catch (e: SDKException) {
                e.printStackTrace()
            }
        }
    }

    fun stopPICC() {
        if (piccReader != null) {
            piccReader!!.stopSearchCard()
            /*try {
                piccReader.release();
            } catch (SDKException e) {
                e.printStackTrace();
            }*/
        }
    }

    fun releaseAll() {

  
        try {
            if (magCardReader != null) {
                magCardReader!!.stopSearchCard()
                magCardReader = null
                _log.writeLog("mag stop")
            }
            if (iccReader != null) {
                iccReader!!.stopSearchCard()
                iccReader!!.release()
                iccReader = null
                _log.writeLog("icc stop")
            }
            if (piccReader != null) {
                piccReader!!.stopSearchCard()
                piccReader!!.release()
                piccReader = null
                _log.writeLog("picc stop")
            }
        } catch (e: SDKException) {
            e.printStackTrace()
        }
    }

    fun contactPowerOn(): Boolean {
        try {
            mContactCard = iccReader!!.connectCard(VCC.VOLT_5 , OperatorMode.EMV_MODE)
            //mContactCard =  iccReader!!.connectCard(VCC.VOLT_3, OperatorMode.ISO_MODE, SpeedMode.HIGH)
        } catch (e: SDKException) {
            _log.writeLog("IC>>> " + e.localizedMessage)
            e.printStackTrace()
        }
        return mContactCard != null
    }



    private class SafeContinuation<T>(private val continuation: Continuation<T>) {
        private val wasResumed = AtomicBoolean(false)

        fun tryResume(value: T) {
            if (wasResumed.compareAndSet(false, true)) {
                continuation.resume(value)
            }
        }
    }
    private suspend fun detectCard(): Int? = suspendCancellableCoroutine { rawCont ->
        val cont = SafeContinuation(rawCont)
        releaseAll()

        try {
            magCardReader = MagCardReader.getInstance()
            magCardReader!!.startSearchCard(60000, MagCardCallback { result, card ->
                if (result == 0) {
                    track2 = card.getTrackInfos(MagneticCard.TRACK_2).data
                    cont.tryResume(MAGNETIC_CARD)
                } else cont.tryResume(null)
            })

            iccReader = IccReader.getInstance(SlotType.USER_CARD)
            iccReader!!.startSearchCard(60000, IccReaderCallback { result ->
                cont.tryResume(if (result == 0) ICC_CARD else null)
            })

            piccReader = PiccReader.getInstance()
            piccReader!!.startSearchCard(60000, PiccReaderCallback { result, _ ->
                if (result == 0) {
                    try { mEmvContactlessCard = EmvContactlessCard.connect() } catch (_: Exception) {}
                    cont.tryResume(CONTACTLESS_CARD)
                } else cont.tryResume(null)
            })
        } catch (e: Exception) {
            cont.tryResume(null)
        }
    }

    override fun stopTrans() {
        _log.writeLog("stopTrans")
        usercancel = true
        releaseAll()
    }


    fun parseTrack2(track2in: String) : Boolean{
        _log.writeLog( "track2:***")
        try {
            val trk2 = track2in.replace("F", "")

            var index = trk2.indexOf("=")
            if (index == -1) {
                index = trk2.indexOf("D")
            }

            var cardNumber = ""
            if (trk2.length >= index) {
                cardNumber = trk2.substring(0, index)
            }
            var expiryDate = ""
            if (trk2.length >= index + 5) {
                expiryDate = trk2.substring(index + 1, index + 5)
            }
            var serviceCode = ""
            if (trk2.length >= index + 8) {
                serviceCode = trk2.substring(index + 5, index + 8)
            }

            _log.writeLog("cardNumber:****${cardNumber.takeLast(4)} expireDate:$expiryDate serviceCode:$serviceCode")

            track2 = trk2
            if (pan == "") pan = cardNumber
            if (expdt == 0) expdt = expiryDate.toInt()
            if (servicecode == "") servicecode = serviceCode
        }catch (e: Exception){
            _log.writeLog("track2 parse fail [${e.localizedMessage}]")
            return false
        }
        return true
    }

    fun getf55() : String{


        val tagList = arrayOf(
            //primary
            "9F26", "9F27",	"9F10", "9F37", "9F36",
            "95", "9A", "9C", "9F02", "9F03", "5F2A",
            "82", "9F1A", "9F33", "9F34", "84", "9F6E",
            "5F34", "5F28",
            //optional
            "4F", "9F08", "9F35", "9F1E", "9F53", "9F09",
            "9F41", "9F4C", "CB", "9B", "50", "9F24"
        )
        var field55 = ""

        tagList.forEach {
            val buf = emv_l2_func.EmvDatabaseValueGetEx(Integer.valueOf(it,16))

            if (buf != null) {
                val tagdata = buf.toHex()
                field55 += it + Integer.toHexString(buf.size).padStart(2,'0').uppercase() + tagdata.uppercase()
            }
        }


        return field55
    }


    fun isMasterCard(aid :String): Boolean{
        if(aid.startsWith("A000000004"))return true
        return false
    }
    fun isVisa(aid :String): Boolean{
        if(aid.startsWith("A000000003"))return true
        return false
    }
    fun isMIR(aid :String): Boolean{
        if(aid.startsWith("A000000658"))return true
        return false
    }


    private fun fillemvdata(iccdata : String){
        _log.writeLog("fillemvdata")


        val tags = TLVUtil.buildTLVList(iccdata)
        tags.forEach {
            when(it.tag){
                "84"->{
                    aid = it.value
                    _log.writeLog("AID: $aid")
                    if(isMIR(aid))applabel = "MIR"
                    if(isVisa(aid))applabel = "VISA"
                    if(isMasterCard(aid))applabel = "MASTERCARD"
                }
                "9F26"->{
                    cryptogram = it.value
                    _log.writeLog( "CRYPT: $cryptogram")
                }
                "9F27"->{
                    cid = it.value
                    _log.writeLog("CID: $cid")
                }
                "9B"->{
                    tsi = it.value.padStart(4,'0')
                    _log.writeLog("TSI: $tsi")
                }
                "95"->{
                    tvr = it.value
                    _log.writeLog("TVR: $tvr")
                }
                "82"->{
                    if(isbitset(it.value.toBits(),10)){
                        cvm = "CDCVM"
                    }
                }
                "50"->{
                    _log.writeLog("LABEL: ${it.value.toString().fromHex()}")
                    if(it.value.toString().fromHex() == "MIR PAY"){
                        cvm = "CDCVM"
                    }
                }
                "9F24"->{
                    par = it.value.toString().fromHex()
                    _log.writeLog("PAR: $par")
                    if(it.value.toString().fromHex() != ""){
                        cvm = "CDCVM"
                    }
                }
                "5F28" -> {
                    country = it.value.toInt().toString()
                    _log.writeLog("COUNTRY: $country")
                }
            }
        }
        _log.writeLog("CVM: $cvm")
    }




        private suspend fun waitRemoveCard() = suspendCancellableCoroutine { cont ->
            _log.writeLog("waitRemoveCard")

            when(cardtp){
                CONTACTLESS_CARD->{
                    try {
                        mEmvContactlessCard!!.deactive { // this api will return when detect the card is remove
                            cont.resume(Unit)
                        }
                    }catch (_: Exception){
                        cont.resume(Unit)
                    }
                }
                ICC_CARD->{
                    try {
                        while (iccReader!!.isCardPresent) {
                        }
                        cont.resume(Unit)
                    }catch (_: Exception){
                        cont.resume(Unit)
                    }
                }
                else->{
                    cont.resume(Unit)
                }
            }

        }

    private suspend fun beepBad(){
        Beeper.getInstance().beepNonBlock(1000, 200)
        delay(100)
        Beeper.getInstance().beepNonBlock(1000, 200)
    }


    private suspend fun readMifare() : Boolean{
        _log.writeLog("readMifare")

        try {
            mMifareClassic = MifareClassic.connect()

//         pan = "6375560005672636"
//         track2 = "6375560005672636=28091200000000000123"
//         expdt = 928
//        return true

            var sectorData: String = ""
            var blockData: String? = receiveblock(4) ?: return false
            sectorData += blockData
            blockData = receiveblock(5) ?: return false
            sectorData += blockData
            blockData = receiveblock(6) ?: return false
            sectorData += blockData

            track2 = sectorData.fromHex().take(37).replace('D', '=')
            pan = sectorData.fromHex().take(16)
            expdt = 928
        }catch (e : Exception){
            _log.writeLog("MIFARE ERR [${e.localizedMessage}]")
            return false
        }

        return true
    }

    private suspend fun retryCardRead(statusCallback: suspend (PayStatus, String) -> Unit, message: String): Int {
        statusCallback(PayStatus.WAIT_FOR_CARD, message)
        beepBad()
        delay(100)
        waitRemoveCard()
        return readCard(statusCallback)
    }
    private suspend fun readCard(statusCallback: suspend (status: PayStatus, text: String) -> Unit): Int {
        val cardType = detectCard() ?: return -1 // null = cancelled or timeout

        cardtp = cardType
        return when (cardType) {
            MAGNETIC_CARD -> handleMagneticCard()
            ICC_CARD -> handleIccCard(statusCallback)
            CONTACTLESS_CARD -> handleContactlessCard(statusCallback)
            else -> -3
        }
    }

    private fun handleMagneticCard(): Int {
        _log.writeLog("MAGNETIC")
        return if (parseTrack2(track2)) {
            if (onlinePin() == 0) 0 else -2
        } else -3
    }
    private suspend fun runEmvStep(label: String, block: () -> Int): Int {
        val rc = block()
        _log.writeLog("$label = $rc")
        return rc
    }
    private suspend fun handleIccCard(statusCallback: suspend (PayStatus, String) -> Unit): Int {
        _log.writeLog("ICC")
        cardtp = ICC_CARD

        if (emv_l2_func.EmvCmdCardTypeSet(0) != 0 || !contactPowerOn()) {
            return retryCardRead(statusCallback, "Reading problem. Try Again")
        }

        statusCallback(PayStatus.PROCESSING, "Processing")
        Beeper.getInstance().beepNonBlock(1000, 200)
        delay(200)

        val rc1 = runEmvStep("BuildCandidateList") { emv_l2_func.EmvEpContactBuildCandidatelist(false, true) }
        val rc2 = runEmvStep("ApplicationSelect") { emv_l2_func.EmvEpContactApplicationSelect() }
        val rc3 = runEmvStep("InitiateApplication") { emv_l2_func.EmvEpContactInitiateApplication() }
        val rc4 = runEmvStep("ReadApplicationData") { emv_l2_func.EmvEpContactReadApplicationData() }
        val rc5 = runEmvStep("DataAuth") { emv_l2_func.EmvEpContactDataAuthentcation() }
        val rc6 = runEmvStep("Restrict") { emv_l2_func.EmvEpContactProcessingRestricitions() }
        val rc7 = runEmvStep("CardholderVerification") {
            val res = emv_l2_func.EmvEpContactCardholderVerification()
            if (res != 0) return@runEmvStep -2 else 0
        }
        val rc8 = runEmvStep("RiskManagement") { emv_l2_func.EmvEpContactTerminalRiskManagement() }
        val rc9 = runEmvStep("ActionAnalysis") { emv_l2_func.EmvEpContactTerminalActionAnalysis() }
        val rc10 = runEmvStep("CardActionAnalysis") {
            val advice = BooleanArray(1)
            emv_l2_func.EmvEpContactCardActionAnalysis(advice)
        }

        return listOf(rc1, rc2, rc3, rc4, rc5, rc6, rc7, rc8, rc9, rc10)
            .firstOrNull { it != 0 } ?: 0
    }

    private suspend fun handleContactlessCard(statusCallback: suspend (PayStatus, String) -> Unit): Int {
        _log.writeLog("CONTACTLESS")
        cardtp = CONTACTLESS_CARD

        val rcPrepare = runEmvStep("BuildCombination") { emv_l2_func.EmvEpContactlessBuildCombination() }

        if (rcPrepare != 0) {
            if (readMifare()) {
                cardtp = MAGNETIC_CARD
                return if (parseTrack2(track2)) 0 else -3
            }
            return retryCardRead(statusCallback, "Try again...")
        }

        val txResult = runEmvStep("ContactlessTransaction") {
            emv_l2_func.EmvEpContactlessTransaction(false)
        }

        val sw = emv_l2_func.EmvCmdStatusWordGet()
        _log.writeLog("Contactless SW = ${ISOUtil.byte2hex(sw)}")

        return when (txResult) {
            EMV_ERROR_VALUE.EMV_SELECT_NEXT,
            131 -> retryCardRead(statusCallback, "Use contact interface")
            EMV_ERROR_VALUE.EMV_TRY_AGAIN -> retryCardRead(statusCallback, "Try again...")
            EMV_ERROR_VALUE.EMV_TRY_AGAIN_SEEPHONE -> retryCardRead(statusCallback, "Please see phone")
            else -> {
                try {
                    Beeper.getInstance().beepNonBlock(1000, 500)
                } catch (e: Exception) {
                    _log.writeLog("Beep error: ${e.message}")
                }
                stopPICC()
                _log.writeLog("Contactless Result = $txResult")
                txResult
            }
        }
    }

    fun finishTransaction(receivedResponse: TransactionData) : Int{
        _log.writeLog("finishTransaction")
        var resptag71 = ""
        var resptag72 = ""
        var resptag91 = ""
        var resptag8A = ""
        var resptag89 = ""


        val tags = TLVUtil.buildTLVList(receivedResponse.iccdata)
        tags.forEach {
            when(it.tag){
                "71"->{
                    resptag71 = "71"+"%02X".format(it.value.length.div(2))+it.value
                    _log.writeLog("TAG71: $resptag71")
                }
                "72"->{
                    resptag72 = "72"+"%02X".format(it.value.length.div(2))+it.value
                    _log.writeLog("TAG72: $resptag72")
                }
                "91"->{
                    resptag91 = it.value//"AA87FB2D539937A80318"
                    _log.writeLog("TAG91: $resptag91")
                }
                "8A"->{
                    resptag8A = it.value
                    _log.writeLog("TAG8A: $resptag8A")
                }
                "89"->{
                    resptag89 = it.value
                    _log.writeLog("TAG89: $resptag89")
                }
            }
        }
        if(cardtp == ICC_CARD) {
            if (receivedResponse.isSuccess) {
                if (receivedResponse.transtype == OperationType.REFUND.ordinal) {
                    _log.writeLog("Refund complete")
                    return 0
                }
                val needadvice = BooleanArray(1)
                val ret = emv_l2_func.EmvEpContactCompletion(
                    0,
                    ByteUtil.hexStr2Bytes(resptag8A),
                    resptag8A.length.div(2),
                    ByteUtil.hexStr2Bytes(resptag91),
                    resptag91.length.div(2),
                    ByteUtil.hexStr2Bytes(resptag89),
                    resptag89.length.div(2),
                    ByteUtil.hexStr2Bytes(resptag71 + resptag72),
                    (resptag71 + resptag72).length.div(2),
                    needadvice
                )


                _log.writeLog("After complete: $ret")


                _log.writeLog("Finalizing EMV data...")


                tsi = emv_l2_func.EmvDatabaseValueGetEx(0x9B).toHex()
                _log.writeLog("TSI: $tsi")

                tvr = emv_l2_func.EmvDatabaseValueGetEx(0x95).toHex()
                _log.writeLog("TVR: $tvr")

                return ret

            }else{
                return -1
            }
        }
        return 0
    }

    private fun isEmvOnlineRequired(result: Int): Boolean {
        return result == EMV_ERROR_VALUE.EMV_REQUIRE_ONLINE ||
                result == EMV_ERROR_VALUE.EMV_REQUIRE_ONLINE_LONG_TAP ||
                result == EMV_ERROR_VALUE.EMV_REQUIRE_ONLINE_2END_TAP ||
                result == EMV_ERROR_VALUE.EMV_REQUIRE_ONLINE_2END_TAP_IF_HAS_SCRIPT ||
                result == EMV_ERROR_VALUE.EMV_REQUIRE_ONLINE_2END_TAP_IF_HAS_SCRIPT_OR_IAD
    }

    private suspend fun performTransaction(
        operationType: OperationType,
        amount: Long,
        currency: String,
        trace: Int,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)? = null,
        extras: (TransactionData) -> Unit = {},
        goOnline: suspend (TransactionData) -> TransactionData
    ) {
        val config = _cfgUtils.readConfig()
        val currInfo = config.currencies?.find { it.currencyName == currency }
        val currCode = currInfo?.currencyCode ?: run {
            statusCallback(PayStatus.ERROR, "Wrong Currency")
            beepBad()
            return
        }

        if (initTrans(config, currCode, amount, operationType, emvAppCallback) != 0) {
            statusCallback(PayStatus.ERROR, "Failed on Init")
            beepBad()
            return
        }

        statusCallback(PayStatus.WAIT_FOR_CARD, "Wait for card")

        val result = readCard(statusCallback)
        when (result) {
            -1 -> { statusCallback(PayStatus.ERROR, "Transaction cancelled"); return }
            -2 -> { statusCallback(PayStatus.ERROR, "Cardholder verification error"); beepBad(); return }
            -3 -> { statusCallback(PayStatus.ERROR, "Bad Card"); beepBad(); return }
        }

        if (cardtp != MAGNETIC_CARD && cardtp != MIFARE_CARD) {
            if (!isEmvOnlineRequired(result)) {
                statusCallback(PayStatus.ERROR, "Transaction failed ($result)")
                beepBad()
                return
            }

            val tTrack2 = emv_l2_func.EmvDatabaseValueGetEx(0x57)
            if (tTrack2 == null || !parseTrack2(tTrack2.toHex())) {
                statusCallback(PayStatus.ERROR, "Card read error (no track2)")
                beepBad()
                return
            }

            val tPanSN = emv_l2_func.EmvDatabaseValueGetEx(0x5F34)
            if (tPanSN?.size == 1) {
                seqnum = ISOUtil.padleft(ISOUtil.bcd2int(tPanSN, 0, tPanSN.size).toString(), 3, '0').toInt()
            }

            if (cardtp == CONTACTLESS_CARD && emv_l2_func.EmvGetCVM().toInt() == 32) {
                if (onlinePin() != 0) {
                    statusCallback(PayStatus.ERROR, "Cardholder verification error")
                    beepBad()
                    return
                }
            }

            iccdata = getf55()
            fillemvdata(iccdata)
        }

        statusCallback(PayStatus.PROCESSING, "Processing")

        val transData = TransactionData(
            tid = config.terminal!!.TerminalID!!,
            mid = config.terminal!!.MerchantID!!,
            stan = trace,
            pan = pan,
            amount = amount,
            currencycode = currCode,
            expdt = expdt,
            iccdata = iccdata,
            pin = pinblock,
            track2 = track2,
            cardseqnum = seqnum,
            cardtype = cardtp,
            pintrans = pintrans,
            isfallback = isFallback
        ).apply {
            extras(this)
        }

        val receivedResponse = goOnline(transData)
        val finishRc = finishTransaction(receivedResponse)

        val operation = Operation(
            id = _operationDB.operationDao().getId(),
            operation = operationType.ordinal,
            isCancel = operationType.name.contains("CANCEL", ignoreCase = true),
            terminalID = config.terminal?.TerminalID ?: "-",
            merchantID = config.terminal?.MerchantID ?: "-",
            currency = currency,
            currencyExponent = currInfo.transCurrencyExponent ?: 1,
            transDateTime = LocalDateTime.now(),
            amount = amount,
            card = pan,
            expdt = expdt,
            trace = trace,
            cid = cid,
            tsi = tsi,
            tvr = tvr,
            cvm = cvm,
            cryptogram = cryptogram,
            aid = aid,
            transDateTimeHost = LocalDateTime.now(),
            authCode = receivedResponse.authcode,
            RRN = receivedResponse.refnum,
            respCode = receivedResponse.respcode,
            isSuccess = receivedResponse.isSuccess,
            transHash = receivedResponse.transHash,
            transHashLink = receivedResponse.transHashLink,
            passport = receivedResponse.passport,
            numberOfPayments = receivedResponse.paymentsCount,
            accountNumber = receivedResponse.accountNumber
        )

        if (finishRc != 0 && operation.isSuccess) {
            _log.writeLog("Transaction Declined on Final ($finishRc)")
            operation.isSuccess = false
            makeAutoCancel(operation)
        }

        if (receivedResponse.respcode == "Z2" || receivedResponse.respcode == "Z3") {
            makeAutoCancel(operation)
        }

        _operationDB.operationDao().insertOperation(operation)
        printReceipt(operation)

        if (operation.isSuccess) {
            statusCallback(PayStatus.SUCCESS, "Success")
        } else {
            val errorText = when (receivedResponse.respcode) {
                "Z1" -> "Can't format to host"
                "Z2" -> "Response not received"
                "Z3" -> "Can't format from host"
                "116" -> "Insufficient funds"
                else -> "Declined"
            }
            statusCallback(PayStatus.ERROR, errorText)
        }
    }

    private suspend fun makeAutoCancel(operation: Operation){
        _log.writeLog("makeAutoCancel")
        _operationDB.operationDao().insertAutoCancel(
            AutoCancel(id=1,
                operation = operation.operation,
                amount = operation.amount,
                terminalID = operation.terminalID,
                merchantID = operation.merchantID,
                currency = operation.currency,
                transDateTime = operation.transDateTime,
                transDateTimeHost = operation.transDateTimeHost,
                respCode = operation.respCode,
                card = operation.card,
                fee = operation.fee,
                cardtype = operation.cardtype,
                pintrans = operation.pintrans,
                isfallback = operation.isfallback,
                expdt = operation.expdt,
                trace = operation.trace)
        )
    }

    override suspend fun pay(
        amount: Long,
        currency: String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline: suspend (transData: TransactionData) -> TransactionData,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)?
    ) {
        val trace = incrementTransactionNumberAndGet()
        performTransaction(
            operationType = OperationType.PURCHASE,
            amount = amount,
            currency = currency,
            trace = trace,
            statusCallback = statusCallback,
            emvAppCallback = emvAppCallback,
            goOnline = goOnline
        )
    }

    override suspend fun installment(
        amount: Long,
        currency: String,
        passport: String,
        paymentsCount: String,
        accountNumber: String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline: suspend (transData: TransactionData) -> TransactionData,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)?
    ) {
        val trace = incrementTransactionNumberAndGet()
        performTransaction(
            operationType = OperationType.INSTALLMENT,
            amount = amount,
            currency = currency,
            trace = trace,
            statusCallback = statusCallback,
            emvAppCallback = emvAppCallback,
            goOnline = goOnline,
            extras = {
                it.passport = passport
                it.paymentsCount = paymentsCount
                it.accountNumber = accountNumber
            }
        )
    }

    override suspend fun repayment(
        amount: Long,
        currency: String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline: suspend (transData: TransactionData) -> TransactionData,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)?
    ) {
        val trace = incrementTransactionNumberAndGet()
        performTransaction(
            operationType = OperationType.REPAYMENT,
            amount = amount,
            currency = currency,
            trace = trace,
            statusCallback = statusCallback,
            emvAppCallback = emvAppCallback,
            goOnline = goOnline
        )
    }



    override suspend fun cancelPay(
        amount: Long,
        currency: String,
        rrn: String,
        trace: Int,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline: suspend (transData: TransactionData) -> TransactionData,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)?,
        isInstallment: Boolean?
    ) {
        performTransaction(
            operationType = if (isInstallment == true) OperationType.INSTALLMENT else OperationType.PURCHASE,
            amount = amount,
            currency = currency,
            trace = trace,
            statusCallback = statusCallback,
            emvAppCallback = emvAppCallback,
            goOnline = goOnline,
            extras = {
                it.refnum = rrn
                it.cancel = true
            }
        )
    }

    override suspend fun refund(
        amount: Long,
        currency: String,
        rrn: String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline: suspend (transData: TransactionData) -> TransactionData,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)?
    ) {
        val trace = incrementTransactionNumberAndGet()
        performTransaction(
            operationType = OperationType.REFUND,
            amount = amount,
            currency = currency,
            trace = trace,
            statusCallback = statusCallback,
            emvAppCallback = emvAppCallback,
            goOnline = goOnline,
            extras = {
                it.refnum = rrn
            }
        )
    }

    override suspend fun cancelRefund(
        amount: Long,
        currency: String,
        rrn: String,
        trace: Int,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline: suspend (transData: TransactionData) -> TransactionData,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)?
    ) {
        performTransaction(
            operationType = OperationType.REFUND,
            amount = amount,
            currency = currency,
            trace = trace,
            statusCallback = statusCallback,
            emvAppCallback = emvAppCallback,
            goOnline = goOnline,
            extras = {
                it.refnum = rrn
                it.cancel = true
            }
        )
    }



    fun receiveblock(id : Int) : String?{
        val rcAuthBlock = mMifareClassic?.authenticate( id,'A'.code,  KEYA_SECTOR0, mMifareClassic?.uid!!.toHex().take(8).toBits().toByteArray())

        if (rcAuthBlock != true) {
            _log.writeLog("****************** block $id authenticate failed*******************")
        } else {
            _log.writeLog("-------------------authenticate block $id success---------------------")
            var block: ByteArray? = mMifareClassic?.readBlock(id)
            _log.writeLog("BLOCK $id: ${block?.toHex()}")
            return block?.toHex()
        }

        return null
    }

    fun writeblock(id : Int, data : ByteArray){
        val rcAuthBlock = mMifareClassic?.authenticate( id,'A'.code,  KEYA_SECTOR0, mMifareClassic?.uid!!.toHex().take(8).toBits().toByteArray())

        if (rcAuthBlock != true) {
            _log.writeLog("****************** block $id authenticate failed*******************")
        } else {
            _log.writeLog("-------------------authenticate block $id success---------------------")
            mMifareClassic?.writeBlock(id,data)
            _log.writeLog("[WRITE]BLOCK $id: ${data.toHex()}")

        }


    }


    override fun printReceipt(operation: Operation) {
        _log.writeLog("printReciept")
        when(operation.operation){
            OperationType.PURCHASE.ordinal ->{
                printMTR(operation, "SALE", "DEBIT")
            }
            OperationType.REFUND.ordinal ->{
                printMTR(operation, "REFUND", "CREDIT")
            }
            OperationType.INSTALLMENT.ordinal ->{
                printMTR(operation, "INSTALLMENT", "DEBIT")
            }
            OperationType.REPAYMENT.ordinal ->{
                printMTR(operation, "REPAYMENT", "CREDIT")
            }
            else ->{
                _log.writeLog("No Receipt instructions")
            }
        }
    }


    fun printMTR(operation: Operation, transText: String, operType : String){
        val config = common?.core?.getConfig()

        val merchId = operation.merchantID
        val terminalId = operation.terminalID
        val last4card = operation.card.takeLast(4)
        val expdt = operation.expdt.toString().padStart(4,'0').take(2)+"/"+operation.expdt.toString().padStart(4,'0').takeLast(2)
        val currName = operation.currency
        val amount = "%f".format(operation.amount.toDouble() / operation.currencyExponent.toDouble()).trimTrailingZero()
        val lot = operation.id.toString().padStart(6,'0')
        val ticket = operation.trace.toString().padStart(6,'0')
       // var billNumber = "682630"
        val authCode = operation.authCode
        val rrn = operation.RRN
        val respcode = operation.respCode
        val dateHost = operation.transDateTimeHost?.let {DateTimeFormatter.ofPattern("yyyy/MM/dd hh:mm:ss").format(it)}
        val datePOS = DateTimeFormatter.ofPattern("yyyy/MM/dd hh:mm:ss").format(operation.transDateTime)
        val tsi = operation.tsi
        val cvm = operation.cvm
        val tvr = operation.tvr
        val aid = operation.aid
        val cid = operation.cid
        val crypt = operation.cryptogram
        val transHash = operation.transHash
        val transHashLink = operation.transHashLink

        val header = config?.terminal?.header ?: ""
        //val transHash = "3pavwakLJBKk7Ug6Btvbzhifx2ZhMFBzGvEsMEz5rSLNc1hwB4eCPtT6tWRm8aVRh9Dzd8pVeTKsKAMzbjNdaWJP"


        val printTask = PrintTask()
        val printer = Printer.getInstance()
        val canvas = PrintCanvas()
        val paint = Paint()

        printTask.gray = 130



        paint.typeface = Typeface.DEFAULT_BOLD //Typeface.DEFAULT
        paint.textSize = 16f //22f 30f
        canvas.drawText("----------------------------------------------------------------", paint)
        paint.typeface = Typeface.DEFAULT
        paint.textSize = 22f


//        val icon: Bitmap = BitmapFactory.decodeResource(_context.resources, R.drawable.logo_streampay_col )
//        canvas.drawBitmap(getResizedBitmap(icon,120,380),paint)

        val logoFile = File(_context.filesDir, "logo.png")
        val logoBitmap: Bitmap = if (logoFile.exists()) {
            BitmapFactory.decodeFile(logoFile.absolutePath)
        } else {
            BitmapFactory.decodeResource(_context.resources, R.drawable.logo_streampay_col)
        }

        canvas.drawBitmap(getResizedBitmap(logoBitmap, 120, 380),  paint)


        //canvas.drawText("                               DFMX",paint)
        //canvas.drawText("                              Network",paint)
        paint.typeface = Typeface.DEFAULT_BOLD
        paint.textSize = 16f
        canvas.drawText("----------------------------------------------------------------", paint)
        paint.typeface = Typeface.DEFAULT
        paint.textSize = 22f
        canvas.drawText(header,paint)
//        canvas.drawText("StreamPay S.A.",paint)
//        canvas.drawText("RUT: 217300360018",paint)
//        canvas.drawText("Av. Agraciada 2770, Montevideo, 11800, Uruguay",paint)

        //canvas.drawText("CrossFinance",paint)
        //canvas.drawText("Office 301, Al Saaha Tower W,",paint)
        //canvas.drawText("Burj Khalifa, Dubai, UAE",paint)
        //canvas.drawText("TAX: 1014703",paint)
        canvas.drawText("Merchant:    $merchId",paint)
        canvas.drawText("Terminal:    $terminalId",paint)
        paint.typeface = Typeface.DEFAULT_BOLD
        paint.textSize = 16f
        canvas.drawText("----------------------------------------------------------------", paint)

        paint.textSize = 22f
        canvas.drawText("CARD:    **** **** **** $last4card",paint)
        paint.typeface = Typeface.DEFAULT
        canvas.drawText("Exp:    $expdt",paint)
        paint.typeface = Typeface.DEFAULT_BOLD
        canvas.drawText("OPERATION TYPE:    $operType",paint)
        paint.typeface = Typeface.DEFAULT
        paint.textSize = 30f
        canvas.drawText("                     $transText"+if(operation.isCancel)" (cancel)" else "",paint)
        paint.typeface = Typeface.DEFAULT_BOLD
        if(operation.isSuccess) {
            canvas.drawText("            AUTHORISED", paint)
        }else{
            canvas.drawText("                   DECLINED", paint)
        }
        canvas.drawText("TOTAL:    $currName $amount",paint)

        paint.typeface = Typeface.DEFAULT_BOLD
        paint.textSize = 16f
        canvas.drawText("----------------------------------------------------------------", paint)
        paint.typeface = Typeface.DEFAULT
        paint.textSize = 22f


        canvas.drawText("Lot:    $lot",paint)
        canvas.drawText("Ticket:    $ticket",paint)
        //canvas.drawText("Bill Number:    $billNumber",paint)
        if(authCode != null && authCode != "") {
            canvas.drawText("Authorization:    $authCode", paint)
        }
        if(rrn != null && rrn != "") {
            canvas.drawText("Reference:    $rrn", paint)
        }
        if(respcode != null && respcode != "") {
            canvas.drawText("Response code:    $respcode", paint)
        }
//        if(dateHost != null && dateHost != "") {
//            canvas.drawText("Date (HOST):    $dateHost", paint)
//        }
        canvas.drawText("Date (POS):    $datePOS",paint)

        if(tsi != null && tsi != ""){
            canvas.drawText("TSI:    $tsi", paint)
        }
        if(cvm != null && cvm != ""){
            canvas.drawText("CVM:    $cvm", paint)
        }
        if(tvr != null && tvr != ""){
            canvas.drawText("TVR:    $tvr", paint)
        }
        if(aid != null && aid != ""){
            canvas.drawText("APP:    $aid", paint)
        }
        if(crypt != null && crypt != ""){
            canvas.drawText("CRYPT:    $crypt", paint)
        }
        if(cid != null && cid != ""){
            canvas.drawText("CID:    $cid", paint)
        }

        if((transHash != null && transHash != "") || (transHashLink != null && transHashLink != "")) {
            paint.typeface = Typeface.DEFAULT_BOLD
            paint.textSize = 16f
            canvas.drawText("----------------------------------------------------------------", paint)
            paint.typeface = Typeface.DEFAULT
            paint.textSize = 22f

            if(transHash != ""){
            canvas.drawText("Transaction Hash:    $transHash", paint)
            }
            if(transHashLink != "") {
                val qrCodeBitmap: Bitmap =
                    generateQRCode("$transHashLink", 390, 390)
                canvas.drawBitmap(qrCodeBitmap, paint)
            }
        }


        val ret = printer.status
        _log.writeLog("printer status：$ret")
        if (Printer.PRINTER_STATUS_PAPER_LACK == ret) {
            _log.writeLog("The printer is short of paper, please pack the paper")
        }
        _log.writeLog("printing...")
        if (ret == Printer.PRINTER_OK) {
            printTask.setPrintCanvas(canvas)
            printer.startPrint(printTask) { _, _->

            }
        }
    }

    fun generateQRCode(text: String, width: Int, height: Int): Bitmap {
        val hints = Hashtable<EncodeHintType, String>()
        hints[EncodeHintType.CHARACTER_SET] = "UTF-8"

        val bitMatrix: BitMatrix = MultiFormatWriter().encode(
            text,
            BarcodeFormat.QR_CODE,
            width,
            height,
            hints
        )

        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.RGB_565)
        for (x in 0 until width) {
            for (y in 0 until height) {
                bitmap.setPixel(x, y, if (bitMatrix[x, y]) -0x1000000 else -0x1)
            }
        }
        return bitmap
    }

    fun getResizedBitmap(
        bm: Bitmap,
        newHeight: Int,
        newWidth: Int
    ): Bitmap? {
        val width = bm.width
        val height = bm.height
        val scaleWidth = newWidth.toFloat() / width
        val scaleHeight = newHeight.toFloat() / height

// create a matrix for the manipulation
        val matrix = Matrix()

// resize the bit map
        matrix.postScale(scaleWidth, scaleHeight)

// recreate the new Bitmap
        return Bitmap.createBitmap(bm, 0, 0, width, height, matrix, false)
    }


    private val _prefs by lazy { _context.getSharedPreferences("DRIVER_DATA", Context.MODE_PRIVATE) }

    var lastTransactionNumber: Int
        get() = _prefs.getInt("KEY_LAST_TRANSACTION_NUMBER", 1)
        set(value) = _prefs.edit {
            putInt("KEY_LAST_TRANSACTION_NUMBER", value)
        }

    override fun incrementTransactionNumberAndGet(): Int {
        if (lastTransactionNumber >= 999999) {
            lastTransactionNumber = 1
        } else {
            lastTransactionNumber++
        }
        return lastTransactionNumber
    }


    fun onlinePin() : Int{
        val pblock = ByteArray(16)
        val result = intArrayOf(0)
        val ped = Ped.getInstance()
        val padView = PadView()
        padView.titleMsg = "Secure Keyboard"
        padView.pinTips = "Please Enter Online PIN:"
        ped.setPinPadView(padView)
        ped.setPinInputViewRandom(false)
        val cdl = CountDownLatch(1)
        var pinCardNo: String
        if (pan.length >= 12) {
            pinCardNo = pan.substring(pan.length - 13, pan.length - 1)
            pinCardNo = ISOUtil.padleft(pinCardNo, pinCardNo.length + 4, '0')
        } else pinCardNo = ISOUtil.padleft(pan, 16, '0')
        val finalPinCardNo = pinCardNo
        var expectPinlen = "0,4,5,6,7,8,9,10,11,12"


        val finalexpectPinlen = expectPinlen
        object : Thread() {
            override fun run() {
                ped.getPinBlock(
                    KeySystem.MS_DES,
                    PIN_INDEX,
                    PinBlockFormat.PIN_BLOCK_FORMAT_0,
                    finalexpectPinlen,
                    finalPinCardNo
                ) { i, bytes ->
                    result[0] = i
                    _log.writeLog(

                        "cb_ped_online_pin_get errno =$i"
                    )
                    when (i) {
                        PedRetCode.NO_PIN -> {pintrans = false }
                        PedRetCode.TIMEOUT -> {pintrans = false }
                        PedRetCode.ENTER_CANCEL -> {pintrans = false }
                        0 -> {                                         //listener.showMsg("get pin block: "+ISOUtil.byte2hex(bytes),Presenter.MSG_CONTENT);
                            //listener.showMsg("test pin end: true ",Presenter.MSG_RESULT);
                            System.arraycopy(bytes, 0, pblock, 0, bytes.size)
                            pinblock = pblock.toHex().take(bytes.size*2)
                            //_log.writeLog("PINBLOCK: $pinblock")
                            pintrans = true
                            cvm = "Online PIN"
                        }
                        else -> { pintrans = false }
                    }
                    cdl.countDown()
                }
            }
        }.start()
        try {
            cdl.await()
        } catch (e: InterruptedException) {
            e.printStackTrace()
        }
        return result[0]
    }

    override fun getSerial() : String {
        return DevConfig.getSN()
    }


}