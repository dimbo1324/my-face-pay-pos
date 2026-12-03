package com.pos.core.DI

import android.content.Context
import com.pos.core.Common
import com.pos.core.TMS.TMS
import com.pos.core.TerminalCore
import com.pos.core.config.ConfigUtils
import com.pos.core.crypto.ICrypto
import com.pos.core.crypto.SecureISO
import com.pos.core.crypto.newpos.NewPosCrypto
import com.pos.core.logger.LogDatabase
import com.pos.core.logger.Logger
import com.pos.core.network.IFormatter
import com.pos.core.network.formatters.MTR
import com.pos.core.payment.OperationDatabase
import com.pos.core.terminal.ITerminal
import com.pos.core.terminal.newpos.NewPosTerminal
import dagger.*
import javax.inject.Singleton


internal object AppLibrary {
    lateinit var appComponent: AppComponent

    fun initComponent(
        context: Context
    ) {
        appComponent = DaggerAppComponent.builder()
            .context(context)
            .build()
    }

    fun getComponent() = appComponent


}



@Component(modules = [AppModule::class])
@Singleton
interface AppComponent{

    fun inject(Common: Common)

    val core : TerminalCore

    @Component.Builder
    interface Builder {

        @BindsInstance
        fun context(context: Context): Builder

        fun build(): AppComponent
    }
}


@Module
internal class AppModule {

    @Provides
    @Singleton
    fun provideTMS(context: Context, logger: Logger, configUtils: ConfigUtils, terminal: ITerminal) : TMS {
        return TMS(context ,logger ,configUtils, terminal)
    }

    @Provides
    @Singleton
    fun provideLog(context: Context, database: LogDatabase) : Logger{
        return Logger(context, database)
    }


    @Provides
    @Singleton
    fun provideFormatter(cfgUtils: ConfigUtils, logger: Logger, crypto:ICrypto, secureISO: SecureISO) : IFormatter {
        //could be multiple formatters in future. Setup it here.
        return MTR(logger,crypto, secureISO, cfgUtils)
    }

    @Provides
    @Singleton
    fun provideTerminal(cfgUtils: ConfigUtils, logger: Logger, context: Context, db : OperationDatabase) : ITerminal {
        //could be multiple terminals in future. Setup it here.
        return NewPosTerminal(logger,cfgUtils, context, db)
    }

    @Provides
    @Singleton
    fun provideCrypto(logger: Logger) : ICrypto {
        //could be multiple crypto modules in future. Setup it here.
        return NewPosCrypto(logger)
    }

    @Provides
    @Singleton
    fun provideConfigUtils(context: Context,logger: Logger) : ConfigUtils {
        return ConfigUtils(context,logger)
    }


    @Provides
    @Singleton
    fun provideOperationDatabase(context: Context): OperationDatabase {
        return OperationDatabase.createDatabase(context = context)
    }

    @Provides
    @Singleton
    fun provideLogsDatabase(context: Context): LogDatabase {
        return LogDatabase.createDatabase(context = context)
    }
}